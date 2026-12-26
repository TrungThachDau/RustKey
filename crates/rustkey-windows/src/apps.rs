//! Lists running apps and Start menu shortcuts with executable targets.

use std::collections::BTreeMap;
use std::ffi::OsString;
use std::fs;
use std::os::windows::ffi::OsStringExt;
use std::path::{Path, PathBuf};
use std::ptr::null_mut;

use anyhow::{Context, Result, bail};
use windows::Win32::Foundation::{ERROR_CANCELLED, HWND as ShellHwnd};
use windows::Win32::System::Com::{
    CLSCTX_INPROC_SERVER, COINIT_APARTMENTTHREADED, CoCreateInstance, CoInitializeEx,
    CoTaskMemFree, CoUninitialize, IPersistFile, STGM_READ,
};
use windows::Win32::UI::Shell::Common::COMDLG_FILTERSPEC;
use windows::Win32::UI::Shell::{
    FOLDERID_CommonPrograms, FOLDERID_Programs, FOS_FILEMUSTEXIST, FOS_FORCEFILESYSTEM,
    FileOpenDialog, IFileOpenDialog, IShellLinkW, KNOWN_FOLDER_FLAG, SHGetKnownFolderPath,
    SIGDN_FILESYSPATH, ShellLink,
};
use windows::core::{Interface, PCWSTR, PWSTR, w};
use windows_sys::Win32::Foundation::{HWND, LPARAM};
use windows_sys::Win32::UI::WindowsAndMessaging::{EnumWindows, IsWindowVisible};

use crate::win;

#[derive(Clone, Debug)]
pub struct App {
    pub name: String,
    pub path: String,
}

impl App {
    fn from_exe(path: &Path) -> Option<Self> {
        if !path.is_absolute() || !path.extension()?.eq_ignore_ascii_case("exe") {
            return None;
        }
        Some(Self {
            name: path.file_stem()?.to_str()?.to_owned(),
            path: path.to_str()?.to_owned(),
        })
    }
}

/// Reactor's workers use the thread pool; Shell UI needs a dedicated STA.
fn on_shell_thread<T: Send + 'static>(
    work: impl FnOnce() -> Result<T> + Send + 'static,
) -> Result<T> {
    std::thread::Builder::new()
        .name("RustKey Shell".into())
        .spawn(move || {
            // SAFETY: this is a fresh thread; a successful initialization is balanced below.
            unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED).ok()? };
            let result = work();
            // SAFETY: all COM objects created by `work` have been released.
            unsafe { CoUninitialize() };
            result
        })?
        .join()
        .map_err(|_| anyhow::anyhow!("Luồng hộp thoại Windows dừng bất thường."))?
}

pub fn discover() -> Result<Vec<App>> {
    on_shell_thread(|| {
        let mut apps: BTreeMap<String, App> = BTreeMap::new();
        // SAFETY: enumeration is synchronous; `apps` is live for the call.
        if unsafe { EnumWindows(Some(collect_window), (&mut apps as *mut _) as LPARAM) } == 0 {
            return Err(std::io::Error::last_os_error()).context("Không thể liệt kê cửa sổ.");
        }
        let mut buffer = vec![0; 32_768];
        for folder in [FOLDERID_CommonPrograms, FOLDERID_Programs] {
            // SAFETY: the identifier is valid; the result is owned by the caller.
            match unsafe { SHGetKnownFolderPath(&folder, KNOWN_FOLDER_FLAG(0), None) } {
                Ok(raw) => scan_shortcuts(&take_path(raw), &mut buffer, &mut apps),
                Err(error) => win::log(&format!("cannot find Start menu folder: {error}")),
            }
        }
        let mut apps: Vec<_> = apps.into_values().collect();
        apps.sort_by_cached_key(|app| app.name.to_lowercase());
        Ok(apps)
    })
}

unsafe extern "system" fn collect_window(hwnd: HWND, state: LPARAM) -> i32 {
    // SAFETY: `hwnd` is supplied by EnumWindows and `state` points to its caller's map.
    if unsafe { IsWindowVisible(hwnd) } != 0
        && let Some(path) = win::window_app_path(hwnd)
        && let Some(app) = App::from_exe(Path::new(&path))
    {
        let apps = unsafe { &mut *(state as *mut BTreeMap<String, App>) };
        apps.insert(path.to_lowercase(), app);
    }
    1
}

fn scan_shortcuts(dir: &Path, buffer: &mut [u16], apps: &mut BTreeMap<String, App>) {
    let entries = match fs::read_dir(dir) {
        Ok(entries) => entries,
        Err(error) => {
            win::log(&format!(
                "cannot read Start menu folder {}: {error}",
                dir.display()
            ));
            return;
        }
    };
    for entry in entries {
        let entry = match entry {
            Ok(entry) => entry,
            Err(error) => {
                win::log(&format!("cannot read Start menu entry: {error}"));
                continue;
            }
        };
        let path = entry.path();
        if entry.file_type().is_ok_and(|kind| kind.is_dir()) {
            scan_shortcuts(&path, buffer, apps);
        } else if path
            .extension()
            .is_some_and(|ext| ext.eq_ignore_ascii_case("lnk"))
        {
            match shortcut_target(&path, buffer) {
                Ok(Some(mut app)) => {
                    if let Some(name) = path.file_stem().and_then(|name| name.to_str()) {
                        app.name = name.to_owned();
                    }
                    apps.insert(app.path.to_lowercase(), app);
                }
                Ok(None) => {}
                Err(error) => {
                    win::log(&format!("cannot read shortcut {}: {error}", path.display()))
                }
            }
        }
    }
}

fn shortcut_target(path: &Path, buffer: &mut [u16]) -> windows::core::Result<Option<App>> {
    use std::os::windows::ffi::OsStrExt;
    let shortcut: Vec<_> = path.as_os_str().encode_wide().chain([0]).collect();
    buffer[0] = 0;
    // SAFETY: COM is initialized, the shortcut is null terminated and the buffer is writable.
    unsafe {
        let link: IShellLinkW = CoCreateInstance(&ShellLink, None, CLSCTX_INPROC_SERVER)?;
        link.cast::<IPersistFile>()?
            .Load(PCWSTR(shortcut.as_ptr()), STGM_READ)?;
        link.GetPath(buffer, null_mut(), 0)?;
    }
    let Some(end) = buffer.iter().position(|&unit| unit == 0) else {
        return Ok(None);
    };
    let target = OsString::from_wide(&buffer[..end]);
    Ok(App::from_exe(Path::new(&target)))
}

pub fn pick_executable(owner: isize) -> Result<Option<App>> {
    on_shell_thread(move || {
        let owner = (owner != 0).then_some(ShellHwnd(owner as *mut _));
        // SAFETY: COM is initialized, and the supplied HWND is an optional dialog owner.
        let path = unsafe {
            let dialog: IFileOpenDialog =
                CoCreateInstance(&FileOpenDialog, None, CLSCTX_INPROC_SERVER)?;
            dialog.SetTitle(w!("Chọn tệp thực thi"))?;
            dialog.SetFileTypes(&[COMDLG_FILTERSPEC {
                pszName: w!("Tệp thực thi (*.exe)"),
                pszSpec: w!("*.exe"),
            }])?;
            dialog.SetOptions(dialog.GetOptions()? | FOS_FORCEFILESYSTEM | FOS_FILEMUSTEXIST)?;
            match dialog.Show(owner) {
                Ok(()) => take_path(dialog.GetResult()?.GetDisplayName(SIGDN_FILESYSPATH)?),
                Err(error) if error.code() == ERROR_CANCELLED.to_hresult() => return Ok(None),
                Err(error) => return Err(error.into()),
            }
        };
        let Some(app) = App::from_exe(&path) else {
            bail!("Hãy chọn một tệp .exe hợp lệ.");
        };
        Ok(Some(app))
    })
}

fn take_path(raw: PWSTR) -> PathBuf {
    // SAFETY: the Shell returned a null-terminated path allocated with CoTaskMemAlloc.
    unsafe {
        let path = PathBuf::from(OsString::from_wide(raw.as_wide()));
        CoTaskMemFree(Some(raw.0.cast()));
        path
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn app_requires_an_absolute_executable_path() {
        assert!(App::from_exe(Path::new(r"C:\Tools\Editor.EXE")).is_some());
        assert!(App::from_exe(Path::new(r"C:\Tools\Editor.lnk")).is_none());
        assert!(App::from_exe(Path::new("Editor.exe")).is_none());
    }
}
