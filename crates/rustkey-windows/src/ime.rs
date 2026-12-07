//! Cooperation with the optional RustKey text service (`rustkey_tsf.dll`).
//!
//! The text service is a regular Windows input method (TSF). Applications
//! where it is active type through it, so the keyboard hook must leave their
//! keys alone. Everywhere else the hook keeps working as before.

use std::fs;
use std::os::windows::ffi::OsStrExt;
use std::path::{Path, PathBuf};
use std::ptr::{null, null_mut};

use anyhow::{Context, Result, bail};
use windows_sys::Win32::Foundation::{CloseHandle, ERROR_SUCCESS, FreeLibrary};
use windows_sys::Win32::System::LibraryLoader::{GetProcAddress, LoadLibraryW};
use windows_sys::Win32::System::Registry::{HKEY_LOCAL_MACHINE, RRF_RT_REG_SZ, RegGetValueW};
use windows_sys::Win32::System::Threading::OpenEventW;
use windows_sys::Win32::UI::Shell::{IsUserAnAdmin, ShellExecuteW};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    GetForegroundWindow, GetWindowThreadProcessId, IDYES, MB_ICONERROR, MB_ICONINFORMATION,
    MB_ICONQUESTION, MB_OK, MB_YESNO, MessageBoxW, SW_HIDE,
};

use crate::win::{log, wide};

/// Command line switch that installs the text service.
pub const INSTALL_ARG: &str = "--install-ime";
/// Command line switch that removes the text service.
pub const UNINSTALL_ARG: &str = "--uninstall-ime";

const DLL_NAME: &str = "rustkey_tsf.dll";
/// Must match `CLSID_RUSTKEY` of the `rustkey-tsf` crate.
const CLSID_KEY: &str = r"SOFTWARE\Classes\CLSID\{7E2C1F3A-5B0D-4E8A-9C61-3D5A8F2B7E10}\InprocServer32";
const SYNCHRONIZE: u32 = 0x0010_0000;
const TITLE: &str = "RustKey";

/// Whether the foreground application hosts the active text service.
///
/// The text service publishes a named event `Local\RustKey.Ime.<pid>` for
/// every process in which it is active.
pub fn active_in_foreground() -> bool {
    let mut pid = 0;
    // SAFETY: `pid` is a valid out pointer; a null window yields pid 0.
    unsafe { GetWindowThreadProcessId(GetForegroundWindow(), &mut pid) };
    if pid == 0 {
        return false;
    }
    let name = wide(&format!("Local\\RustKey.Ime.{pid}"));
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
    let key = wide(CLSID_KEY);
    // SAFETY: valid string; no data buffer is requested.
    let status = unsafe {
        RegGetValueW(
            HKEY_LOCAL_MACHINE,
            key.as_ptr(),
            null(),
            RRF_RT_REG_SZ,
            null_mut(),
            null_mut(),
            null_mut(),
        )
    };
    status == ERROR_SUCCESS
}

/// Handles `--install-ime` / `--uninstall-ime`: elevates if needed, then
/// reports the result in a message box (the process has no console).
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
    match result {
        Ok(text) => message(&text, false),
        Err(error) => message(&format!("Lỗi: {error:#}"), true),
    }
}

/// Asks the user to confirm, then starts the elevated install/uninstall.
/// Runs on its own thread so the dialogs never stall the keyboard hook.
pub fn request(install: bool) {
    std::thread::spawn(move || confirm_and_run(install));
}

/// Registers the text service without asking, unless it already is.
pub fn ensure_installed() {
    if !installed() {
        std::thread::spawn(|| run_command(true));
    }
}

fn confirm_and_run(install: bool) {
    let question = if install {
        "Cài đặt bộ gõ RustKey vào Windows (IME)?\n\nCần quyền quản trị. Ở các ứng dụng hỗ trợ IME, \
         RustKey sẽ gõ qua IME; các ứng dụng khác vẫn dùng cách gõ hiện tại."
    } else {
        "Gỡ bộ gõ RustKey (IME) khỏi Windows?\n\nCần quyền quản trị."
    };
    if confirm(question) {
        run_command(install);
    }
}

fn install_service() -> Result<String> {
    let source = dll_beside_launcher()?;
    let target = install_dir()?.join(DLL_NAME);
    if let Some(dir) = target.parent() {
        fs::create_dir_all(dir).with_context(|| format!("không tạo được {}", dir.display()))?;
    }
    replace_file(&source, &target)?;
    call_export(&target, c"DllRegisterServer")?;
    Ok(format!(
        "Đã cài đặt bộ gõ RustKey.\n\nChọn \"RustKey\" trong thanh ngôn ngữ (Win + Space) để dùng. \
         Có thể cần mở lại ứng dụng đang chạy.\n\n{}",
        target.display()
    ))
}

fn uninstall_service() -> Result<String> {
    let target = install_dir()?.join(DLL_NAME);
    let library = if target.is_file() { target.clone() } else { dll_beside_launcher()? };
    call_export(&library, c"DllUnregisterServer")?;
    remove_file(&target);
    if let Some(dir) = target.parent() {
        let _ = fs::remove_dir(dir);
    }
    Ok("Đã gỡ bộ gõ RustKey.\n\nCác ứng dụng đang chạy sẽ ngừng dùng nó sau khi mở lại.".to_owned())
}

fn dll_beside_launcher() -> Result<PathBuf> {
    let exe = crate::bundle::launcher_exe()?;
    let dll = exe
        .parent()
        .context("không xác định được thư mục của rustkey.exe")?
        .join(DLL_NAME);
    if !dll.is_file() {
        bail!("không tìm thấy {DLL_NAME} cạnh rustkey.exe");
    }
    Ok(dll)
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
    let old = target.with_extension("dll.old");
    let _ = fs::remove_file(&old);
    fs::rename(target, &old).with_context(|| format!("không ghi đè được {}", target.display()))?;
    fs::copy(source, target).with_context(|| format!("không sao chép được {}", target.display()))?;
    Ok(())
}

fn remove_file(path: &Path) {
    if fs::remove_file(path).is_err() {
        let old = path.with_extension("dll.old");
        let _ = fs::remove_file(&old);
        let _ = fs::rename(path, old);
    }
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
    show(text, flags);
}

fn confirm(text: &str) -> bool {
    show(text, MB_YESNO | MB_ICONQUESTION) == IDYES
}

fn show(text: &str, flags: u32) -> i32 {
    let text = wide(text);
    let title = wide(TITLE);
    // SAFETY: valid null terminated strings; no owner window.
    unsafe { MessageBoxW(null_mut(), text.as_ptr(), title.as_ptr(), flags) }
}
