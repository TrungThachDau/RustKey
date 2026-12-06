//! Tells the tray process that this process hosts the text service, so its
//! keyboard hook can leave the keys to the text service.
//!
//! The marker is a named event, `Local\RustKey.Ime.<process id>`, that exists
//! while at least one thread of the process has the text service active.

use std::sync::{Mutex, OnceLock};

use windows::Win32::Foundation::{CloseHandle, HANDLE};
use windows::Win32::System::LibraryLoader::GetModuleFileNameW;
use windows::Win32::System::Threading::{CreateEventW, GetCurrentProcessId};
use windows::core::PCWSTR;

struct Marker {
    users: usize,
    /// Handle of the event, stored as an integer to keep the static `Send`.
    handle: isize,
}

static MARKER: Mutex<Marker> = Mutex::new(Marker { users: 0, handle: 0 });

fn event_name() -> Vec<u16> {
    // SAFETY: GetCurrentProcessId has no preconditions.
    let pid = unsafe { GetCurrentProcessId() };
    format!("Local\\RustKey.Ime.{pid}\0").encode_utf16().collect()
}

/// Whether this process is the Remote Desktop client that shows WSLg and
/// RemoteApp windows. The text service stays out of it: the keyboard hook of
/// the tray process types there (by pasting), so both would type twice.
pub fn is_remote_host() -> bool {
    static REMOTE: OnceLock<bool> = OnceLock::new();
    *REMOTE.get_or_init(|| {
        let mut buffer = [0u16; 520];
        // SAFETY: the buffer length is bounded by the slice.
        let len = unsafe { GetModuleFileNameW(None, &mut buffer) } as usize;
        let path = String::from_utf16_lossy(&buffer[..len.min(buffer.len())]);
        path.rsplit(['\\', '/'])
            .next()
            .is_some_and(|name| name.eq_ignore_ascii_case("msrdc.exe"))
    })
}

/// A thread activated the text service.
pub fn enter() {
    if is_remote_host() {
        return;
    }
    let Ok(mut marker) = MARKER.lock() else { return };
    marker.users += 1;
    if marker.users == 1 {
        let name = event_name();
        // SAFETY: `name` is a null terminated UTF-16 string.
        if let Ok(handle) = unsafe { CreateEventW(None, true, false, PCWSTR(name.as_ptr())) } {
            marker.handle = handle.0 as isize;
        }
    }
}

/// A thread deactivated the text service.
pub fn leave() {
    let Ok(mut marker) = MARKER.lock() else { return };
    marker.users = marker.users.saturating_sub(1);
    if marker.users == 0 && marker.handle != 0 {
        // SAFETY: the handle was returned by CreateEventW and is closed once.
        unsafe {
            let _ = CloseHandle(HANDLE(marker.handle as *mut _));
        }
        marker.handle = 0;
    }
}
