//! Tells the tray process where the text service is active.
//!
//! Markers are scoped to the UI thread that owns the TSF manager. The tray
//! process can therefore distinguish another UI thread in the same process.

use std::collections::HashMap;
use std::sync::{Mutex, OnceLock};

use windows::Win32::Foundation::{CloseHandle, HANDLE};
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

/// Hosts that should type through the tray hook instead of editing a TSF range.
pub fn is_hook_only_host() -> bool {
    static HOOK_ONLY: OnceLock<bool> = OnceLock::new();
    *HOOK_ONLY.get_or_init(|| {
        std::env::current_exe().ok().is_some_and(|path| {
            path.file_name()
                .and_then(|name| name.to_str())
                .is_some_and(hook_only_executable)
        })
    })
}

fn hook_only_executable(name: &str) -> bool {
    [
        "msrdc.exe", // WSLg / RemoteApp
        "WindowsTerminal.exe",
        "OpenConsole.exe",
        "conhost.exe",
    ]
    .iter()
    .any(|host| name.eq_ignore_ascii_case(host))
}

/// Owns the tray marker for a focused key sink or a live composition.
pub struct ThreadMarker(MarkerKey);

impl ThreadMarker {
    pub fn focused() -> Option<Self> {
        Self::open(MarkerKind::Active)
    }

    pub fn composing() -> Option<Self> {
        Self::open(MarkerKind::Composing)
    }

    fn open(kind: MarkerKind) -> Option<Self> {
        if is_hook_only_host() {
            return None;
        }
        // SAFETY: GetCurrentThreadId has no preconditions.
        let thread = unsafe { GetCurrentThreadId() };
        let key = MarkerKey { thread, kind };
        enter_marker(key)?;
        Some(Self(key))
    }
}

impl Drop for ThreadMarker {
    fn drop(&mut self) {
        leave_marker(self.0);
    }
}

fn markers() -> &'static Mutex<HashMap<MarkerKey, Marker>> {
    MARKERS.get_or_init(|| Mutex::new(HashMap::new()))
}

fn enter_marker(key: MarkerKey) -> Option<()> {
    let mut markers = markers().lock().ok()?;
    if let Some(marker) = markers.get_mut(&key) {
        marker.users = marker.users.saturating_add(1);
        return Some(());
    }
    // SAFETY: GetCurrentProcessId has no preconditions.
    let process = unsafe { GetCurrentProcessId() };
    let name = event_name(process, key.thread, key.kind)
        .encode_utf16()
        .collect::<Vec<_>>();
    // SAFETY: `name` is a null terminated UTF-16 string.
    let handle = unsafe { CreateEventW(None, true, false, PCWSTR(name.as_ptr())) }.ok()?;
    markers.insert(
        key,
        Marker {
            users: 1,
            handle: handle.0 as isize,
        },
    );
    Some(())
}

fn leave_marker(key: MarkerKey) {
    let Ok(mut markers) = markers().lock() else {
        return;
    };
    let remove = if let Some(marker) = markers.get_mut(&key) {
        marker.users = marker.users.saturating_sub(1);
        marker.users == 0
    } else {
        false
    };
    if remove {
        let Some(marker) = markers.remove(&key) else {
            return;
        };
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
    fn terminal_and_remote_hosts_are_hook_only_but_editors_are_not() {
        for name in [
            "WINDOWSTERMINAL.EXE",
            "OpenConsole.exe",
            "conhost.exe",
            "msrdc.exe",
        ] {
            assert!(hook_only_executable(name), "{name}");
        }
        for name in ["Code.exe", "notepad.exe", "WindowsTerminalHelper.exe"] {
            assert!(!hook_only_executable(name), "{name}");
        }
    }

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
