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
use windows::Win32::System::Com::{
    CLSCTX_INPROC_SERVER, COINIT_APARTMENTTHREADED, CoCreateInstance, CoInitializeEx,
    CoUninitialize,
};
use windows::Win32::UI::Input::KeyboardAndMouse::HKL;
use windows::Win32::UI::TextServices::{
    CLSID_TF_InputProcessorProfiles, ITfInputProcessorProfileMgr, TF_IPPMF_DONTCARECURRENTINPUTLANGUAGE,
    TF_IPPMF_ENABLEPROFILE, TF_IPPMF_FORSESSION, TF_PROFILETYPE_INPUTPROCESSOR,
};
use windows::core::GUID;
use windows_sys::Win32::Foundation::{
    CloseHandle, ERROR_FILE_NOT_FOUND, ERROR_PATH_NOT_FOUND, ERROR_SUCCESS, FreeLibrary,
};
use windows_sys::Win32::System::LibraryLoader::{GetProcAddress, LoadLibraryW};
use windows_sys::Win32::System::Registry::{HKEY_LOCAL_MACHINE, RRF_RT_REG_SZ, RegGetValueW};
use windows_sys::Win32::System::Threading::OpenEventW;
use windows_sys::Win32::UI::Shell::{IsUserAnAdmin, ShellExecuteW};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    GetForegroundWindow, GetWindowThreadProcessId, IDYES, MB_DEFBUTTON2, MB_ICONERROR,
    MB_ICONINFORMATION, MB_ICONQUESTION, MB_OK, MB_SETFOREGROUND, MB_YESNO, MESSAGEBOX_STYLE,
    MessageBoxW, SW_HIDE,
};

use crate::win::{InstanceGuard, log, wide};

/// Command line switch that installs the text service.
pub const INSTALL_ARG: &str = "--install-ime";
/// Command line switch that removes the text service.
pub const UNINSTALL_ARG: &str = "--uninstall-ime";

const DLL_NAME: &str = "rustkey_tsf.dll";
/// Must match `CLSID_RUSTKEY` of the `rustkey-tsf` crate.
const CLSID_KEY: &str = r"SOFTWARE\Classes\CLSID\{7E2C1F3A-5B0D-4E8A-9C61-3D5A8F2B7E10}\InprocServer32";
const CLSID_RUSTKEY: GUID = GUID::from_u128(0x7e2c1f3a_5b0d_4e8a_9c61_3d5a8f2b7e10);
/// Must match `PROFILE_RUSTKEY` of the `rustkey-tsf` crate.
const PROFILE_RUSTKEY: GUID = GUID::from_u128(0xa1d4b6c2_93e7_4f05_8b2a_6c0e9d31f7a4);
const LANG_ENGLISH_US: u16 = 0x0409;
const SYNCHRONIZE: u32 = 0x0010_0000;
const TITLE: &str = "RustKey";
const UPDATE_PROMPT_MUTEX: &str = "Local\\RustKey.ImeUpdatePrompt";

struct ComScope(bool);

impl ComScope {
    fn new() -> Self {
        // SAFETY: balanced by `CoUninitialize` in `drop` when initialization succeeds.
        Self(unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED) }.is_ok())
    }
}

impl Drop for ComScope {
    fn drop(&mut self) {
        if self.0 {
            // SAFETY: matches the successful `CoInitializeEx` call in `new`.
            unsafe { CoUninitialize() };
        }
    }
}

/// Whether the foreground application thread hosts the active text service.
pub fn active_in_foreground() -> bool {
    foreground_thread().is_some_and(|(pid, thread)| active_on_thread(pid, thread))
}

/// Whether that thread owns a TSF composition that must be ended before a
/// switch from IME mode to the keyboard hook.
pub fn composition_in_foreground() -> bool {
    foreground_thread().is_some_and(|(pid, thread)| thread_has_marker(pid, thread, "Composing"))
}

/// Makes the RustKey text-service profile the active Windows input method.
pub fn activate() -> Result<()> {
    let _com = ComScope::new();
    // SAFETY: COM is initialized unless this thread already uses another apartment;
    // in that case, the existing COM context remains valid for the call.
    unsafe {
        let profiles: ITfInputProcessorProfileMgr =
            CoCreateInstance(&CLSID_TF_InputProcessorProfiles, None, CLSCTX_INPROC_SERVER)?;
        profiles.ActivateProfile(
            TF_PROFILETYPE_INPUTPROCESSOR,
            LANG_ENGLISH_US,
            &CLSID_RUSTKEY,
            &PROFILE_RUSTKEY,
            HKL::default(),
            TF_IPPMF_ENABLEPROFILE
                | TF_IPPMF_FORSESSION
                | TF_IPPMF_DONTCARECURRENTINPUTLANGUAGE,
        )?;
    }
    Ok(())
}

fn foreground_thread() -> Option<(u32, u32)> {
    let mut pid = 0;
    // SAFETY: `pid` is a valid out pointer; a null window yields thread 0.
    let thread = unsafe { GetWindowThreadProcessId(GetForegroundWindow(), &mut pid) };
    (pid != 0 && thread != 0).then_some((pid, thread))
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

/// Whether the foreground window uses a keyboard layout/IME of a language
/// other than English (e.g. Japanese, Chinese, Korean). The hook must not
/// interfere with those input methods.
pub fn foreign_layout_in_foreground() -> bool {
    const LANG_ENGLISH: u16 = 0x09;
    // SAFETY: a null window yields thread id 0, which selects the calling thread.
    let (thread, hkl) = unsafe {
        let thread = GetWindowThreadProcessId(GetForegroundWindow(), null_mut());
        (thread, windows_sys::Win32::UI::Input::KeyboardAndMouse::GetKeyboardLayout(thread))
    };
    if thread == 0 {
        return false;
    }
    let language = (hkl as usize & 0xFFFF) as u16;
    language & 0x3FF != LANG_ENGLISH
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
