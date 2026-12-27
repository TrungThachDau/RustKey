//! Tells the tray process where the text service is active.
//!
//! Markers are scoped to the UI thread that owns the TSF manager. The tray
//! process can therefore distinguish another UI thread in the same process.

use std::collections::HashMap;
use std::sync::{Mutex, OnceLock};

use windows::Win32::Foundation::{CloseHandle, HANDLE};
use windows::Win32::System::LibraryLoader::GetModuleFileNameW;
use windows::Win32::System::Threading::{CreateEventW, GetCurrentProcessId, GetCurrentThreadId};
use windows::core::PCWSTR;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
enum MarkerKind {
    Active,
    Composing,
}

#[derive(Clone, Copy, PartialEq, Eq, Hash)]
struct MarkerKey {
    thread: u32,
    kind: MarkerKind,
}

struct Marker {
    users: usize,
    /// Handle of the event, stored as an integer to keep the static `Send`.
    handle: isize,
}

static MARKERS: OnceLock<Mutex<HashMap<MarkerKey, Marker>>> = OnceLock::new();

fn event_name(process: u32, thread: u32, kind: MarkerKind) -> String {
    let suffix = match kind {
        MarkerKind::Active => "Active",
        MarkerKind::Composing => "Composing",
    };
    format!("Local\\RustKey.Ime.{process}.{thread}.{suffix}\0")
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

/// A thread activated the text service. Returns the thread id used to balance
/// this activation during deactivation.
pub fn enter() -> Option<u32> {
    if is_remote_host() {
        return None;
    }
    // SAFETY: GetCurrentThreadId has no preconditions.
    let thread = unsafe { GetCurrentThreadId() };
    enter_marker(MarkerKey {
        thread,
        kind: MarkerKind::Active,
    });
    Some(thread)
}

/// The activated thread is leaving the text service.
pub fn leave(thread: u32) {
    leave_marker(MarkerKey {
        thread,
        kind: MarkerKind::Active,
    });
}

/// A composition became live on `thread`.
pub fn enter_composition(thread: u32) {
    enter_marker(MarkerKey {
        thread,
        kind: MarkerKind::Composing,
    });
}

/// The composition no longer requires keys to pass through to TSF.
pub fn leave_composition(thread: u32) {
    leave_marker(MarkerKey {
        thread,
        kind: MarkerKind::Composing,
    });
}

fn markers() -> &'static Mutex<HashMap<MarkerKey, Marker>> {
    MARKERS.get_or_init(|| Mutex::new(HashMap::new()))
}

fn enter_marker(key: MarkerKey) {
    let Ok(mut markers) = markers().lock() else { return };
    if let Some(marker) = markers.get_mut(&key) {
        marker.users = marker.users.saturating_add(1);
        return;
    }
    // SAFETY: GetCurrentProcessId has no preconditions.
    let process = unsafe { GetCurrentProcessId() };
    let name = event_name(process, key.thread, key.kind)
        .encode_utf16()
        .collect::<Vec<_>>();
    // SAFETY: `name` is a null terminated UTF-16 string.
    let Ok(handle) = (unsafe { CreateEventW(None, true, false, PCWSTR(name.as_ptr())) }) else {
        return;
    };
    markers.insert(
        key,
        Marker {
            users: 1,
            handle: handle.0 as isize,
        },
    );
}

fn leave_marker(key: MarkerKey) {
    let Ok(mut markers) = markers().lock() else { return };
    let remove = if let Some(marker) = markers.get_mut(&key) {
        marker.users = marker.users.saturating_sub(1);
        marker.users == 0
    } else {
        false
    };
    if remove {
        let Some(marker) = markers.remove(&key) else { return };
        // SAFETY: the handle was returned by CreateEventW and is closed once.
        unsafe {
            let _ = CloseHandle(HANDLE(marker.handle as *mut _));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn marker_names_include_the_ui_thread() {
        assert_eq!(
            event_name(12, 34, MarkerKind::Active),
            "Local\\RustKey.Ime.12.34.Active\0"
        );
    }

    #[test]
    fn composition_marker_has_a_distinct_name() {
        assert_eq!(
            event_name(12, 34, MarkerKind::Composing),
            "Local\\RustKey.Ime.12.34.Composing\0"
        );
    }
}