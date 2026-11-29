//! Notifications to the tray process (`rustkey.exe`).

use windows::Win32::Foundation::{LPARAM, WPARAM};
use windows::Win32::System::Diagnostics::Debug::MessageBeep;
use windows::Win32::UI::WindowsAndMessaging::{FindWindowW, MB_OK, PostMessageW, WM_APP};
use windows::core::w;

use crate::store;

/// Same value as `WM_RUSTKEY_RELOAD` of the tray process.
const WM_RUSTKEY_RELOAD: u32 = WM_APP + 10;

/// Persists the language chosen with the hotkey and lets the tray icon follow.
pub fn language_changed(vietnamese: bool) {
    if store::save_language(vietnamese).is_err() {
        return;
    }
    // SAFETY: plain window lookup and message post; failure just means that
    // the tray process is not running.
    unsafe {
        if let Ok(window) = FindWindowW(w!("RustKeyTrayWindow"), None) {
            let _ = PostMessageW(Some(window), WM_RUSTKEY_RELOAD, WPARAM(0), LPARAM(0));
        }
    }
}

/// Plays the system beep.
pub fn beep() {
    // SAFETY: MessageBeep has no memory safety requirements.
    unsafe {
        let _ = MessageBeep(MB_OK);
    }
}
