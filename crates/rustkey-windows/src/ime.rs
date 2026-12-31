//! Cooperation with the optional RustKey text service (`rustkey_tsf.dll`).
//!
//! The text service is a regular Windows input method (TSF). Applications
//! where it is active type through it, so the keyboard hook must leave their
//! keys alone. Everywhere else the hook keeps working as before.

use std::ffi::OsString;
use std::fs;
use std::io;
use std::os::windows::ffi::{OsStrExt, OsStringExt};
use std::path::{Path, PathBuf};
use std::ptr::{null, null_mut};

use anyhow::{Context, Result, bail};
use windows_sys::Win32::Foundation::{
    CloseHandle, ERROR_FILE_NOT_FOUND, ERROR_PATH_NOT_FOUND, ERROR_SUCCESS, FreeLibrary, HWND,
};
use windows_sys::Win32::System::LibraryLoader::{GetProcAddress, LoadLibraryW};
use windows_sys::Win32::System::Registry::{HKEY_LOCAL_MACHINE, RRF_RT_REG_SZ, RegGetValueW};
use windows_sys::Win32::System::Threading::OpenEventW;
use windows_sys::Win32::UI::Input::KeyboardAndMouse::GetKeyboardLayout;
use windows_sys::Win32::UI::Shell::{IsUserAnAdmin, ShellExecuteW};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    GUITHREADINFO, GetGUIThreadInfo, GetWindowThreadProcessId, IDYES, MB_DEFBUTTON2, MB_ICONERROR,
    MB_ICONINFORMATION, MB_ICONQUESTION, MB_OK, MB_SETFOREGROUND, MB_YESNO, MESSAGEBOX_STYLE,
    MessageBoxW, SW_HIDE,
};

use crate::win::{InstanceGuard, log, wide, window_class};

/// Command line switch that installs the text service.
pub const INSTALL_ARG: &str = "--install-ime";
/// Command line switch that removes the text service.
pub const UNINSTALL_ARG: &str = "--uninstall-ime";

const DLL_NAME: &str = "rustkey_tsf.dll";
/// Must match `CLSID_RUSTKEY` of the `rustkey-tsf` crate.
const CLSID_KEY: &str = r"SOFTWARE\Classes\CLSID\{7E2C1F3A-5B0D-4E8A-9C61-3D5A8F2B7E10}\InprocServer32";
const SYNCHRONIZE: u32 = 0x0010_0000;
const TITLE: &str = "RustKey";
const UPDATE_PROMPT_MUTEX: &str = "Local\\RustKey.ImeUpdatePrompt";

pub fn is_console_window(hwnd: HWND) -> bool {
    is_console_window_class(&window_class(hwnd))
}

fn is_console_window_class(class: &str) -> bool {
    matches!(class, "CASCADIA_HOSTING_WINDOW_CLASS" | "ConsoleWindowClass")
}

/// Keyboard focus may be on a child hosted by a different UI thread or process.
pub struct KeyboardTarget {
    pub window: HWND,
    pid: u32,
    thread: u32,
}

impl KeyboardTarget {
    pub fn from_foreground(foreground: HWND) -> Option<Self> {
        let mut pid = 0;
        // SAFETY: output pointers are valid and GUITHREADINFO is sized for the call.
        unsafe {
            let thread = GetWindowThreadProcessId(foreground, &mut pid);
            if thread == 0 {
                return None;
            }
            let mut info = GUITHREADINFO {
                cbSize: std::mem::size_of::<GUITHREADINFO>() as u32,
                ..GUITHREADINFO::default()
            };
            if GetGUIThreadInfo(thread, &mut info) != 0
                && !info.hwndFocus.is_null()
                && info.hwndFocus != foreground
            {
                let mut focus_pid = 0;
                let focus_thread = GetWindowThreadProcessId(info.hwndFocus, &mut focus_pid);
                if focus_thread != 0 {
                    return Some(Self {
                        window: info.hwndFocus,
                        pid: focus_pid,
                        thread: focus_thread,
                    });
                }
            }
            Some(Self { window: foreground, pid, thread })
        }
    }

    pub fn has_active_ime(&self) -> bool {
        active_on_thread(self.pid, self.thread)
    }

    pub fn has_composition(&self) -> bool {
        thread_has_marker(self.pid, self.thread, "Composing")
    }

    /// Leave other languages' layouts and IMEs to Windows.
    pub fn uses_foreign_layout(&self) -> bool {
        const LANG_ENGLISH: u16 = 0x09;
        // SAFETY: GetKeyboardLayout has no memory safety requirements.
        let layout = unsafe { GetKeyboardLayout(self.thread) };
        !layout.is_null() && (layout as usize as u16) & 0x3FF != LANG_ENGLISH
    }
}

fn active_on_thread(pid: u32, thread: u32) -> bool {
    thread_has_marker(pid, thread, "Active")
        // An older registered DLL may still be loaded after updating the tray.
        || marker_exists(&format!("Local\\RustKey.Ime.{pid}"))
}

fn thread_has_marker(pid: u32, thread: u32, kind: &str) -> bool {
    marker_exists(&format!("Local\\RustKey.Ime.{pid}.{thread}.{kind}"))
}

fn marker_exists(name: &str) -> bool {
    let name = wide(name);
    // SAFETY: `name` is a valid null terminated string.
    let event = unsafe { OpenEventW(SYNCHRONIZE, 0, name.as_ptr()) };
    if event.is_null() {
        return false;
    }
    // SAFETY: `event` was returned by OpenEventW and is closed once.
    unsafe { CloseHandle(event) };
    true
}

/// Whether the text service is registered with Windows.
pub fn installed() -> bool {
    match registered_dll() {
        Ok(path) => path.is_some(),
        Err(error) => {
            log(&format!("cannot read the IME registration: {error:#}"));
            false
        }
    }
}

fn registered_dll() -> Result<Option<PathBuf>> {
    let key = wide(CLSID_KEY);
    let mut bytes = 0;
    // SAFETY: `key` is null terminated and `bytes` is a valid size output.
    let status = unsafe {
        RegGetValueW(
            HKEY_LOCAL_MACHINE,
            key.as_ptr(),
            null(),
            RRF_RT_REG_SZ,
            null_mut(),
            null_mut(),
            &mut bytes,
        )
    };
    match status {
        ERROR_FILE_NOT_FOUND | ERROR_PATH_NOT_FOUND => return Ok(None),
        ERROR_SUCCESS => {}
        error => return Err(io::Error::from_raw_os_error(error as i32).into()),
    }

    let mut buffer = vec![0u16; (bytes as usize).div_ceil(2)];
    // SAFETY: `buffer` holds at least `bytes` bytes of writable storage.
    let status = unsafe {
        RegGetValueW(
            HKEY_LOCAL_MACHINE,
            key.as_ptr(),
            null(),
            RRF_RT_REG_SZ,
            null_mut(),
            buffer.as_mut_ptr().cast(),
            &mut bytes,
        )
    };
    if status != ERROR_SUCCESS {
        return Err(io::Error::from_raw_os_error(status as i32).into());
    }
    let end = buffer
        .iter()
        .position(|&unit| unit == 0)
        .context("IME registration is missing a string terminator")?;
    let path = PathBuf::from(OsString::from_wide(&buffer[..end]));
    if !path.is_absolute() {
        bail!("IME registration does not point to an absolute path");
    }
    Ok(Some(path))
}

/// Handles `--install-ime` / `--uninstall-ime`: elevates if needed. A message
/// box (the process has no console) is shown only on failure.
pub fn run_command(install: bool) {
    // SAFETY: IsUserAnAdmin has no preconditions.
    if unsafe { IsUserAnAdmin() } == 0 {
        let arg = if install { INSTALL_ARG } else { UNINSTALL_ARG };
        if let Err(error) = relaunch_elevated(arg) {
            message(&format!("Không thể xin quyền quản trị: {error:#}"), true);
        }
        return;
    }
    let result = if install { install_service() } else { uninstall_service() };
    if let Err(error) = result {
        message(&format!("Lỗi: {error:#}"), true);
    }
}

/// Starts the elevated install/uninstall without asking.
/// Runs on its own thread so the dialogs never stall the keyboard hook.
pub fn request(install: bool) {
    std::thread::spawn(move || run_command(install));
}

/// Installs a missing IME, or offers to update an existing installation.
pub fn ensure_installed() {
    schedule_check(true);
}

/// Checks an existing IME without installing it for first-time users.
pub fn check_for_update() {
    schedule_check(false);
}

fn schedule_check(install_if_missing: bool) {
    std::thread::spawn(move || {
        if let Err(error) = check_installation(install_if_missing) {
            log(&format!("cannot check the IME installation: {error:#}"));
        }
    });
}

fn check_installation(install_if_missing: bool) -> Result<()> {
    let Some(installed) = registered_dll()? else {
        if install_if_missing {
            run_command(true);
        }
        return Ok(());
    };
    let bundled = bundled_dll_path()?;
    if dll_update_needed(&bundled, &installed)?
        && let Some(_prompt) = InstanceGuard::acquire(UPDATE_PROMPT_MUTEX)
        && message_box(
            "DLL IME đã đăng ký bị thiếu hoặc không khớp với bản đi kèm RustKey. \
             Cập nhật IME ngay?\n\nSau khi cập nhật, hãy đóng hẳn rồi mở lại \
             các ứng dụng đang dùng IME.",
            MB_YESNO | MB_ICONQUESTION | MB_DEFBUTTON2 | MB_SETFOREGROUND,
        )? == IDYES
    {
        run_command(true);
    }
    Ok(())
}

fn dll_update_needed(bundled: &Path, installed: &Path) -> Result<bool> {
    let bundled_contents = match fs::read(bundled) {
        Ok(contents) => contents,
        // The standalone executable can be distributed without the optional IME.
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(false),
        Err(error) => return Err(error).with_context(|| format!("reading {}", bundled.display())),
    };
    match fs::read(installed) {
        Ok(contents) => Ok(contents != bundled_contents),
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(true),
        Err(error) => Err(error).with_context(|| format!("reading {}", installed.display())),
    }
}

fn install_service() -> Result<()> {
    let source = dll_beside_launcher()?;
    let target = install_dir()?.join(DLL_NAME);
    if let Some(dir) = target.parent() {
        fs::create_dir_all(dir).with_context(|| format!("không tạo được {}", dir.display()))?;
    }
    replace_file(&source, &target)?;
    call_export(&target, c"DllRegisterServer")
}

fn uninstall_service() -> Result<()> {
    let target = install_dir()?.join(DLL_NAME);
    let library = if target.is_file() { target.clone() } else { dll_beside_launcher()? };
    call_export(&library, c"DllUnregisterServer")?;
    remove_file(&target);
    if let Some(dir) = target.parent() {
        let _ = fs::remove_dir(dir);
    }
    Ok(())
}

fn dll_beside_launcher() -> Result<PathBuf> {
    let dll = bundled_dll_path()?;
    if !dll.is_file() {
        bail!("không tìm thấy {DLL_NAME} cạnh rustkey.exe");
    }
    Ok(dll)
}

fn bundled_dll_path() -> Result<PathBuf> {
    let exe = crate::bundle::launcher_exe()?;
    Ok(exe
        .parent()
        .context("không xác định được thư mục của rustkey.exe")?
        .join(DLL_NAME))
}

/// Program Files is writable by administrators only, which matters because
/// elevated applications load the text service too.
fn install_dir() -> Result<PathBuf> {
    let base = std::env::var_os("ProgramW6432")
        .or_else(|| std::env::var_os("ProgramFiles"))
        .context("ProgramFiles is not set")?;
    Ok(PathBuf::from(base).join("RustKey"))
}

/// Copies `source` over `target`. A loaded DLL cannot be overwritten but can be
/// renamed, so the old copy is moved aside when the copy fails.
fn replace_file(source: &Path, target: &Path) -> Result<()> {
    if fs::copy(source, target).is_ok() {
        return Ok(());
    }
    // A previous `.old` copy may itself still be loaded, so pick a fresh name.
    let stamp = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |elapsed| elapsed.as_secs());
    let old = target.with_extension(format!("dll.{stamp}.old"));
    fs::rename(target, &old).with_context(|| format!("không ghi đè được {}", target.display()))?;
    fs::copy(source, target).with_context(|| format!("không sao chép được {}", target.display()))?;
    remove_stale(target);
    Ok(())
}

/// Best-effort removal of `.old` copies left by earlier replacements.
fn remove_stale(target: &Path) {
    let (Some(dir), Some(stem)) = (target.parent(), target.file_stem().and_then(|s| s.to_str())) else {
        return;
    };
    let Ok(entries) = fs::read_dir(dir) else { return };
    for entry in entries.flatten() {
        let name = entry.file_name();
        let name = name.to_string_lossy();
        if name.starts_with(stem) && name.ends_with(".old") {
            let _ = fs::remove_file(entry.path());
        }
    }
}

fn remove_file(path: &Path) {
    if fs::remove_file(path).is_err() {
        let stamp = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_or(0, |elapsed| elapsed.as_secs());
        let _ = fs::rename(path, path.with_extension(format!("dll.{stamp}.old")));
    }
    remove_stale(path);
}

/// Loads `library` and calls its argument-less COM registration export.
fn call_export(library: &Path, export: &std::ffi::CStr) -> Result<()> {
    let path: Vec<u16> = library.as_os_str().encode_wide().chain(Some(0)).collect();
    // SAFETY: `path` is null terminated; the module is freed before returning
    // and the export is only called while it is loaded. The registration
    // exports of a COM server have the signature `extern "system" fn() -> HRESULT`.
    let hresult = unsafe {
        let module = LoadLibraryW(path.as_ptr());
        if module.is_null() {
            bail!("không nạp được {}", library.display());
        }
        let Some(function) = GetProcAddress(module, export.as_ptr().cast()) else {
            FreeLibrary(module);
            bail!("{} không có hàm {}", library.display(), export.to_string_lossy());
        };
        let function: extern "system" fn() -> i32 = std::mem::transmute::<
            unsafe extern "system" fn() -> isize,
            extern "system" fn() -> i32,
        >(function);
        let hresult = function();
        FreeLibrary(module);
        hresult
    };
    if hresult < 0 {
        bail!("{} trả về lỗi 0x{:08X}", export.to_string_lossy(), hresult as u32);
    }
    Ok(())
}

fn relaunch_elevated(arg: &str) -> Result<()> {
    let exe = crate::bundle::launcher_exe()?;
    let verb = wide("runas");
    let file: Vec<u16> = exe.as_os_str().encode_wide().chain(Some(0)).collect();
    let parameters = wide(arg);
    // SAFETY: all strings are valid and null terminated.
    let result = unsafe {
        ShellExecuteW(null_mut(), verb.as_ptr(), file.as_ptr(), parameters.as_ptr(), null(), SW_HIDE)
    };
    // ShellExecuteW reports success with a value greater than 32.
    if result as usize <= 32 {
        log(&format!("ShellExecuteW runas failed: {}", result as usize));
        bail!("đã hủy hoặc bị từ chối");
    }
    Ok(())
}

fn message(text: &str, error: bool) {
    let flags = MB_OK | if error { MB_ICONERROR } else { MB_ICONINFORMATION };
    if let Err(error) = message_box(text, flags) {
        log(&format!("cannot show the IME message: {error:#}"));
    }
}

fn message_box(text: &str, flags: MESSAGEBOX_STYLE) -> io::Result<i32> {
    let text = wide(text);
    let title = wide(TITLE);
    // SAFETY: valid null terminated strings; no owner window.
    let response = unsafe { MessageBoxW(null_mut(), text.as_ptr(), title.as_ptr(), flags) };
    if response == 0 {
        Err(io::Error::last_os_error())
    } else {
        Ok(response)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn recognizes_windows_terminal_and_classic_console_windows() {
        assert!(is_console_window_class("CASCADIA_HOSTING_WINDOW_CLASS"));
        assert!(is_console_window_class("ConsoleWindowClass"));
        assert!(!is_console_window_class("Chrome_WidgetWin_1"));
    }
    use std::os::windows::io::{FromRawHandle, OwnedHandle};
    use windows_sys::Win32::System::Threading::{
        CreateEventW, GetCurrentProcessId, GetCurrentThreadId,
    };

    fn create_marker(name: &str) -> std::io::Result<OwnedHandle> {
        let name = wide(name);
        // SAFETY: `name` is a null-terminated event name; no security attributes are supplied.
        let event = unsafe { CreateEventW(null(), 1, 0, name.as_ptr()) };
        if event.is_null() {
            return Err(std::io::Error::last_os_error());
        }
        // SAFETY: the returned handle is valid and owned by the caller.
        Ok(unsafe { OwnedHandle::from_raw_handle(event) })
    }

    #[test]
    fn active_ime_supports_current_and_legacy_markers() -> std::io::Result<()> {
        // SAFETY: these functions have no preconditions.
        let (pid, thread) = unsafe { (GetCurrentProcessId(), GetCurrentThreadId()) };
        assert!(!active_on_thread(pid, thread));
        let marker = create_marker(&format!("Local\\RustKey.Ime.{pid}.{thread}.Active"))?;
        assert!(active_on_thread(pid, thread));
        assert!(!active_on_thread(pid, thread ^ 1));
        drop(marker);

        let marker = create_marker(&format!("Local\\RustKey.Ime.{pid}"))?;
        assert!(active_on_thread(pid, thread));
        assert!(!thread_has_marker(pid, thread, "Composing"));
        drop(marker);
        assert!(!active_on_thread(pid, thread));
        Ok(())
    }

    #[test]
    fn ime_update_requires_a_bundle_and_detects_different_dll_contents() -> Result<()> {
        struct Fixture(PathBuf);

        impl Drop for Fixture {
            fn drop(&mut self) {
                let _ = fs::remove_file(self.0.join("bundled.dll"));
                let _ = fs::remove_file(self.0.join("registered.dll"));
                let _ = fs::remove_dir(&self.0);
            }
        }

        let stamp = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)?
            .as_nanos();
        let dir = std::env::temp_dir().join(format!("rustkey-ime-{}-{stamp}", std::process::id()));
        fs::create_dir(&dir)?;
        let fixture = Fixture(dir);
        let bundled = fixture.0.join("bundled.dll");
        let registered = fixture.0.join("registered.dll");

        assert!(!dll_update_needed(&bundled, &registered)?);
        fs::write(&bundled, b"new")?;
        assert!(dll_update_needed(&bundled, &registered)?);
        fs::write(&registered, b"new")?;
        assert!(!dll_update_needed(&bundled, &registered)?);
        fs::write(&registered, b"old")?;
        assert!(dll_update_needed(&bundled, &registered)?);
        Ok(())
    }
}
