//! The background process: low level hooks, tray icon and smart switch.
//!
//! All state lives on the UI thread. Low level hooks and out-of-context win
//! event hooks are delivered to the installing thread through its message
//! loop, so a `thread_local` is enough.

use std::cell::RefCell;
use std::ptr::{null, null_mut};
use std::sync::OnceLock;

use anyhow::{Result, bail};
use rustkey_engine::{Config, KeyInput, OutputOp, Processor};
use windows_sys::Win32::Foundation::{HWND, LPARAM, LRESULT, WPARAM};
use windows_sys::Win32::System::Diagnostics::Debug::MessageBeep;
use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
use windows_sys::Win32::UI::Accessibility::{HWINEVENTHOOK, SetWinEventHook, UnhookWinEvent};
use windows_sys::Win32::UI::HiDpi::{
    DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2, SetProcessDpiAwarenessContext,
};
use windows_sys::Win32::UI::Input::KeyboardAndMouse::{GetKeyState, INPUT, VK_CAPITAL};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    CallNextHookEx, CreateWindowExW, DefWindowProcW, DestroyWindow, DispatchMessageW,
    EVENT_SYSTEM_FOREGROUND, GetForegroundWindow, GetMessageW, GetWindowThreadProcessId, HC_ACTION, HHOOK,
    KBDLLHOOKSTRUCT, MB_OK, MSG, MSLLHOOKSTRUCT, PostMessageW, PostQuitMessage, RegisterClassExW,
    RegisterWindowMessageW, SetWindowsHookExW, TranslateMessage, UnhookWindowsHookEx,
    WH_KEYBOARD_LL, WH_MOUSE_LL, WINEVENT_OUTOFCONTEXT, WINEVENT_SKIPOWNPROCESS, WM_APP,
    WM_CONTEXTMENU, WM_DESTROY, WM_KEYDOWN, WM_LBUTTONDBLCLK, WM_LBUTTONDOWN, WM_LBUTTONUP,
    WM_MBUTTONDOWN, WM_RBUTTONDOWN, WM_RBUTTONUP, WM_SYSKEYDOWN, WM_TIMER, WNDCLASSEXW,
    KillTimer, PBT_APMRESUMEAUTOMATIC, PBT_APMRESUMESUSPEND, SetTimer, WM_DISPLAYCHANGE,
    WM_POWERBROADCAST, WM_WTSSESSION_CHANGE,
};
use windows_sys::Win32::System::RemoteDesktop::{NOTIFY_FOR_THIS_SESSION, WTSRegisterSessionNotification, WTSUnRegisterSessionNotification};

use crate::clipboard::{Job, Paste, Typist};
use crate::ime;
use crate::input::{self, INJECTED_MARKER};
use crate::settings::{AppMemory, ClipboardMode, Settings, TypingMode, load_macros};
use crate::tray::{MenuCommand, MenuState, Tray, WM_TRAY_CALLBACK, show_menu};
use crate::win::{
    self, InstanceGuard, TRAY_WINDOW_CLASS, WM_RUSTKEY_RELOAD, WM_RUSTKEY_SHOW_SETTINGS, wide,
};

/// Posted by the keyboard hook when the switch hotkey changed the language.
const WM_LANGUAGE_CHANGED: u32 = WM_APP + 2;
const INSTANCE_MUTEX: &str = "Local\\RustKey.Tray";

/// Windows that belong to the shell; activating them (e.g. by clicking the
/// tray icon) must not be treated as switching application.
const SHELL_CLASSES: &[&str] = &[
    "Shell_TrayWnd",
    "Shell_SecondaryTrayWnd",
    "NotifyIconOverflowWindow",
    "TopLevelWindowForOverflowXamlIsland",
    "Windows.UI.Core.CoreWindow",
    "XamlExplorerHostIslandWindow",
];

/// Windows silently removes a low level hook whose callback timed out (for
/// example after sleep or a long freeze), so the hooks are reinstalled after
/// power/session events and periodically.
const HOOK_WATCHDOG_TIMER: usize = 1;
const HOOK_WATCHDOG_MS: u32 = 5_000;
const HOOK_SETTLE_TIMER: usize = 2;
const HOOK_SETTLE_MS: u32 = 1_000;

thread_local! {
    static HOST: RefCell<Option<Host>> = const { RefCell::new(None) };
    static HOOKS: RefCell<Option<Hooks>> = const { RefCell::new(None) };
}

/// Installs fresh hooks, then removes the previous ones so no key is missed.
fn reinstall_hooks() {
    match Hooks::install() {
        Ok(fresh) => {
            let old = HOOKS.with(|cell| cell.try_borrow_mut().ok().map(|mut hooks| hooks.replace(fresh)));
            drop(old);
        }
        Err(error) => win::log(&format!("cannot reinstall hooks: {error:#}")),
    }
}

/// Runs `f` with the host state, unless it is missing or already borrowed.
fn with_host<R>(f: impl FnOnce(&mut Host) -> R) -> Option<R> {
    HOST.with(|cell| {
        let mut guard = cell.try_borrow_mut().ok()?;
        guard.as_mut().map(f)
    })
}

struct Host {
    hwnd: HWND,
    processor: Processor,
    settings: Settings,
    tray: Tray,
    own_exe: Option<String>,
    current_app: Option<String>,
    /// Clipboard typing worker; `None` if it could not start.
    typist: Option<Typist>,
    /// Foreground window last checked by [`Host::paste_target`].
    foreground: HWND,
    /// `foreground` is a remote (WSLg) window.
    foreground_remote: bool,
    /// Process id of `foreground`.
    foreground_process: u32,
    /// Foreground window last checked against the exclusions.
    exclusion_window: HWND,
    foreground_excluded: bool,
    /// Last focused control RustKey processed through the hook.
    hook_window: HWND,
    /// A console accepts text, not the browser workaround's temporary character.
    hook_console: bool,
}

impl Host {
    fn config(&self) -> &Config {
        self.processor.config()
    }

    fn tooltip(&self) -> String {
        let config = self.config();
        let language = if config.vietnamese { "Tiếng Việt" } else { "English" };
        format!(
            "RustKey – {language}\n{}",
            config.input_type.name()
        )
    }

    fn refresh_tray(&self) {
        self.tray.show(self.config().vietnamese, &self.tooltip());
    }

    fn menu_state(&self) -> MenuState {
        let config = self.config();
        MenuState {
            vietnamese: config.vietnamese,
            hotkey: config.switch_hotkey.to_string(),
            input_type: config.input_type,
            check_spelling: config.check_spelling,
            use_macro: config.use_macro,
            smart_switch: config.smart_switch,
            ime_installed: ime::installed(),
            typing_ime: self.settings.typing_mode == TypingMode::Ime && ime::installed(),
        }
    }

    fn save(&self) {
        if let Err(error) = self.settings.save() {
            win::log(&format!("cannot save settings: {error:#}"));
        }
    }

    /// Stores the current language for the active application.
    /// Returns `true` if the memory changed.
    fn remember_app(&mut self) -> bool {
        let Some(app) = self.current_app.clone() else {
            return false;
        };
        let config = self.processor.config();
        if !config.smart_switch {
            return false;
        }
        let memory = AppMemory {
            vietnamese: config.vietnamese,
        };
        self.settings.apps.insert(app, memory) != Some(memory)
    }

    /// Applies a new configuration, persists it and updates the icon.
    fn apply_config(&mut self, config: Config) {
        self.processor.set_config(config.clone());
        self.settings.config = config;
        self.remember_app();
        self.save();
        self.refresh_tray();
    }

    fn update_config(&mut self, change: impl FnOnce(&mut Config)) {
        let mut config = self.config().clone();
        change(&mut config);
        self.apply_config(config);
    }

    /// The processor switched language through the hotkey.
    fn language_changed(&mut self) {
        self.settings.config.vietnamese = self.config().vietnamese;
        self.remember_app();
        self.save();
        self.refresh_tray();
    }

    fn reload(&mut self) {
        let was_vietnamese = self.config().vietnamese;
        let was_typing_mode = self.settings.typing_mode;
        self.settings = Settings::load();
        self.exclusion_window = null_mut();
        self.foreground_excluded = false;
        let config = self.settings.config.clone();
        self.processor.set_macros(load_macros());
        self.processor.set_config(config);
        if self.settings.typing_mode != was_typing_mode {
            self.processor.reset_all();
        }
        // The language was switched from the settings window: remember it for
        // the application the user came from, or smart switch would undo it.
        if self.config().vietnamese != was_vietnamese && self.remember_app() {
            self.save();
        }
        self.refresh_tray();
    }

    fn on_foreground(&mut self, hwnd: HWND) {
        self.processor.reset();
        self.foreground = null_mut();
        if self.is_excluded(hwnd) {
            self.current_app = None;
            return;
        }
        if hwnd.is_null() || SHELL_CLASSES.contains(&win::window_class(hwnd).as_str()) {
            return;
        }
        let Some(app) = win::window_process_name(hwnd) else {
            return;
        };
        if Some(&app) == self.own_exe.as_ref() {
            // The settings window: keep the current state.
            return;
        }
        self.current_app = Some(app.clone());

        let config = self.config();
        if !config.smart_switch {
            return;
        }
        match self.settings.apps.get(&app).copied() {
            Some(memory) => {
                let mut new_config = config.clone();
                new_config.vietnamese = memory.vietnamese;
                if new_config != *config {
                    self.apply_config(new_config);
                }
            }
            None => {
                if self.remember_app() {
                    self.save();
                }
            }
        }
    }

    fn is_excluded(&mut self, hwnd: HWND) -> bool {
        if hwnd != self.exclusion_window {
            self.exclusion_window = hwnd;
            self.foreground_excluded = !self.settings.excluded_apps.is_empty()
                && win::window_app_path(hwnd)
                    .is_some_and(|path| self.settings.excludes_app(&path));
            if self.foreground_excluded {
                self.processor.reset_all();
            }
        }
        self.foreground_excluded
    }

    /// How text typed into the foreground window is pasted, or `None` when it
    /// is typed with Unicode key events.
    fn paste_target(&mut self) -> Option<Paste> {
        let clipboard = self.settings.clipboard;
        if clipboard.mode == ClipboardMode::Off {
            return None;
        }
        // SAFETY: GetForegroundWindow has no memory safety requirements.
        let hwnd = unsafe { GetForegroundWindow() };
        if hwnd != self.foreground {
            self.foreground = hwnd;
            self.foreground_remote = win::is_remote_window(hwnd);
            self.foreground_process = 0;
            // UWP apps run outside the process of their frame window.
            if win::window_class(hwnd) != "ApplicationFrameWindow" {
                // SAFETY: `foreground_process` is a valid out pointer.
                unsafe { GetWindowThreadProcessId(hwnd, &mut self.foreground_process) };
            }
        }
        clipboard.applies(self.foreground_remote).then_some(Paste {
            key: clipboard.paste_key,
            remote: self.foreground_remote,
            process: self.foreground_process,
        })
    }

    fn route_key(&mut self, foreground: HWND, event: KeyInput, original: INPUT) -> bool {
        if self.is_excluded(foreground) {
            self.hook_window = null_mut();
            return false;
        }
        let target = ime::KeyboardTarget::from_foreground(foreground);
        let leave_to_windows = target.as_ref().is_some_and(|target| {
            let tsf_owns_key = match self.settings.typing_mode {
                TypingMode::Ime => target.has_active_ime(),
                // Let TSF finish any in-flight word without re-injecting this key.
                TypingMode::Hook => target.has_composition(),
            };
            target.uses_foreign_layout()
                || (tsf_owns_key && !win::is_remote_window(foreground))
        });
        let window = if leave_to_windows {
            null_mut()
        } else {
            target.map_or(foreground, |target| target.window)
        };
        if self.hook_window != window {
            self.processor.handle_mouse_click();
            self.processor.reset_all();
            self.hook_window = window;
            self.hook_console = !window.is_null() && ime::is_console_window(foreground);
        }
        !leave_to_windows && self.handle_key(event, original)
    }

    /// Runs a key event through the hook processor and delivers the output.
    fn handle_key(&mut self, event: KeyInput, original: INPUT) -> bool {
        let output = if self.hook_console {
            self.processor.handle_key_without_browser_workaround(event)
        } else {
            self.processor.handle_key(event)
        };
        if output.beep {
            // SAFETY: MessageBeep has no memory safety requirements.
            unsafe { MessageBeep(MB_OK) };
        }
        if output.language_changed.is_some() {
            // SAFETY: posting to our own window.
            unsafe { PostMessageW(self.hwnd, WM_LANGUAGE_CHANGED, 0, 0) };
        }
        let has_text = output.ops.iter().any(|op| matches!(op, OutputOp::Char(_)));
        let paste = if has_text { self.paste_target() } else { None };
        let mut ops = output.ops;
        if let Some(typist) = &self.typist
            && !typist.is_stalled()
            && (paste.is_some() || typist.is_busy())
        {
            // Earlier output is still being pasted: queue this key behind it,
            // including the original event, to keep the typing order.
            let job = Job {
                ops,
                paste,
                replay: (!output.consumed).then_some(original),
            };
            match typist.submit(job) {
                Ok(()) => return true,
                Err(job) => ops = job.ops,
            }
        }
        input::send(&ops);
        output.consumed
    }

    fn run_command(&mut self, command: MenuCommand) {
        match command {
            MenuCommand::ToggleLanguage => self.update_config(|c| c.vietnamese = !c.vietnamese),
            MenuCommand::InputType(input_type) => self.update_config(|c| c.input_type = input_type),
            MenuCommand::ToggleSpelling => self.update_config(|c| c.check_spelling = !c.check_spelling),
            MenuCommand::ToggleMacro => self.update_config(|c| c.use_macro = !c.use_macro),
            MenuCommand::ToggleSmartSwitch => self.update_config(|c| c.smart_switch = !c.smart_switch),
            MenuCommand::Settings => open_settings(),
            MenuCommand::ToggleIme(install) => ime::request(install),
            MenuCommand::ToggleTypingMode => {
                self.settings.typing_mode = match self.settings.typing_mode {
                    TypingMode::Ime => TypingMode::Hook,
                    TypingMode::Hook => TypingMode::Ime,
                };
                self.processor.reset_all();
                if self.settings.typing_mode == TypingMode::Ime {
                    ime::ensure_installed();
                }
                self.save();
            }
            MenuCommand::Exit => {
                // SAFETY: destroying our own window ends the message loop.
                unsafe { DestroyWindow(self.hwnd) };
            }
        }
    }
}

/// Starts `rustkey.exe --settings`. Runs on a worker thread because the first
/// start extracts the embedded runtime, which must not stall the keyboard hook.
fn open_settings() {
    std::thread::spawn(|| {
        let result = crate::bundle::settings_command().and_then(|mut command| Ok(command.spawn()?));
        if let Err(error) = result {
            win::log(&format!("cannot open settings: {error:#}"));
        }
    });
}

fn taskbar_created_message() -> u32 {
    static MESSAGE: OnceLock<u32> = OnceLock::new();
    *MESSAGE.get_or_init(|| {
        let name = wide("TaskbarCreated");
        // SAFETY: `name` is a valid null terminated string.
        unsafe { RegisterWindowMessageW(name.as_ptr()) }
    })
}

unsafe extern "system" fn keyboard_proc(code: i32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    if code == HC_ACTION as i32 {
        // SAFETY: for HC_ACTION, `lparam` points to a KBDLLHOOKSTRUCT.
        let info = unsafe { &*(lparam as *const KBDLLHOOKSTRUCT) };
        if info.dwExtraInfo != INJECTED_MARKER
            && let Ok(key) = u16::try_from(info.vkCode)
        {
            let down = matches!(u32::try_from(wparam), Ok(WM_KEYDOWN | WM_SYSKEYDOWN));
            // SAFETY: GetKeyState has no memory safety requirements.
            let caps_lock = unsafe { GetKeyState(i32::from(VK_CAPITAL)) } & 1 != 0;
            let event = KeyInput { key, down, caps_lock };
            let original = input::replay_input(info.vkCode, info.scanCode, info.flags);
            // SAFETY: GetForegroundWindow has no memory safety requirements.
            let foreground = unsafe { GetForegroundWindow() };
            if with_host(|host| host.route_key(foreground, event, original)) == Some(true) {
                return 1;
            }
        }
    }
    // SAFETY: forwarding the unmodified hook arguments.
    unsafe { CallNextHookEx(null_mut(), code, wparam, lparam) }
}

unsafe extern "system" fn mouse_proc(code: i32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    if code == HC_ACTION as i32 {
        // SAFETY: for HC_ACTION, `lparam` points to an MSLLHOOKSTRUCT.
        let info = unsafe { &*(lparam as *const MSLLHOOKSTRUCT) };
        let click = matches!(
            u32::try_from(wparam),
            Ok(WM_LBUTTONDOWN | WM_RBUTTONDOWN | WM_MBUTTONDOWN)
        );
        if click && info.dwExtraInfo != INJECTED_MARKER {
            with_host(|host| host.processor.handle_mouse_click());
        }
    }
    // SAFETY: forwarding the unmodified hook arguments.
    unsafe { CallNextHookEx(null_mut(), code, wparam, lparam) }
}

unsafe extern "system" fn foreground_proc(
    _hook: HWINEVENTHOOK,
    _event: u32,
    hwnd: HWND,
    _object: i32,
    _child: i32,
    _thread: u32,
    _time: u32,
) {
    with_host(|host| host.on_foreground(hwnd));
}

unsafe extern "system" fn window_proc(hwnd: HWND, message: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    match message {
        WM_TRAY_CALLBACK => {
            match u32::try_from(lparam & 0xFFFF).unwrap_or(0) {
                WM_LBUTTONDBLCLK => open_settings(),
                WM_LBUTTONUP => {
                    with_host(|host| host.run_command(MenuCommand::ToggleLanguage));
                }
                WM_RBUTTONUP | WM_CONTEXTMENU => {
                    // The menu runs a modal loop: do not hold the host borrow.
                    if let Some(state) = with_host(|host| host.menu_state())
                        && let Some(command) = show_menu(hwnd, &state)
                    {
                        with_host(|host| host.run_command(command));
                    }
                }
                _ => {}
            }
            0
        }
        WM_LANGUAGE_CHANGED => {
            with_host(Host::language_changed);
            0
        }
        WM_RUSTKEY_RELOAD => {
            with_host(Host::reload);
            0
        }
        WM_RUSTKEY_SHOW_SETTINGS => {
            open_settings();
            0
        }
        WM_TIMER if wparam == HOOK_WATCHDOG_TIMER => {
            reinstall_hooks();
            0
        }
        WM_POWERBROADCAST => {
            if matches!(u32::try_from(wparam), Ok(PBT_APMRESUMEAUTOMATIC | PBT_APMRESUMESUSPEND)) {
                reinstall_hooks();
            }
            1
        }
        WM_TIMER if wparam == HOOK_SETTLE_TIMER => {
            // SAFETY: one-shot timer of our own window.
            unsafe { KillTimer(hwnd, HOOK_SETTLE_TIMER) };
            reinstall_hooks();
            0
        }
        WM_WTSSESSION_CHANGE | WM_DISPLAYCHANGE => {
            // Keys pressed around lock/unlock may leave stale composing state.
            with_host(|host| host.processor.reset_all());
            reinstall_hooks();
            // The desktop may not be switched yet; hooks installed too early
            // can end up dead, so install again once it has settled.
            // SAFETY: timer on our own window.
            unsafe { SetTimer(hwnd, HOOK_SETTLE_TIMER, HOOK_SETTLE_MS, None) };
            0
        }
        WM_DESTROY => {
            // SAFETY: ends the message loop of this thread.
            unsafe { PostQuitMessage(0) };
            0
        }
        _ if message == taskbar_created_message() => {
            with_host(|host| host.refresh_tray());
            0
        }
        // SAFETY: default processing with the original arguments.
        _ => unsafe { DefWindowProcW(hwnd, message, wparam, lparam) },
    }
}

fn create_window() -> Result<HWND> {
    let class_name = wide(TRAY_WINDOW_CLASS);
    // SAFETY: the class structure and strings outlive the calls.
    unsafe {
        let instance = GetModuleHandleW(null());
        // SAFETY: WNDCLASSEXW is plain data; all-zero is a valid value.
        let mut class: WNDCLASSEXW = std::mem::zeroed();
        class.cbSize = std::mem::size_of::<WNDCLASSEXW>() as u32;
        class.lpfnWndProc = Some(window_proc);
        class.hInstance = instance;
        class.lpszClassName = class_name.as_ptr();
        if RegisterClassExW(&class) == 0 {
            bail!("RegisterClassExW failed");
        }
        // A hidden top level window (not message-only) so that it receives
        // the "TaskbarCreated" broadcast.
        let hwnd = CreateWindowExW(
            0,
            class_name.as_ptr(),
            class_name.as_ptr(),
            0,
            0,
            0,
            0,
            0,
            null_mut(),
            null_mut(),
            instance,
            null(),
        );
        if hwnd.is_null() {
            bail!("CreateWindowExW failed");
        }
        Ok(hwnd)
    }
}

/// Removes the hooks when dropped.
struct Hooks {
    keyboard: HHOOK,
    mouse: HHOOK,
    foreground: HWINEVENTHOOK,
}

impl Hooks {
    fn install() -> Result<Self> {
        // SAFETY: the hook procedures have the required signatures and live
        // for the whole program.
        let hooks = unsafe {
            let instance = GetModuleHandleW(null());
            Self {
                keyboard: SetWindowsHookExW(WH_KEYBOARD_LL, Some(keyboard_proc), instance, 0),
                mouse: SetWindowsHookExW(WH_MOUSE_LL, Some(mouse_proc), instance, 0),
                foreground: SetWinEventHook(
                    EVENT_SYSTEM_FOREGROUND,
                    EVENT_SYSTEM_FOREGROUND,
                    null_mut(),
                    Some(foreground_proc),
                    0,
                    0,
                    WINEVENT_OUTOFCONTEXT | WINEVENT_SKIPOWNPROCESS,
                ),
            }
        };
        if hooks.keyboard.is_null() {
            bail!("cannot install the keyboard hook");
        }
        Ok(hooks)
    }
}

impl Drop for Hooks {
    fn drop(&mut self) {
        // SAFETY: each handle was returned by the matching install call.
        unsafe {
            if !self.keyboard.is_null() {
                UnhookWindowsHookEx(self.keyboard);
            }
            if !self.mouse.is_null() {
                UnhookWindowsHookEx(self.mouse);
            }
            if !self.foreground.is_null() {
                UnhookWinEvent(self.foreground);
            }
        }
    }
}

/// Runs the input method until "Exit" is chosen.
pub fn run(show_settings: bool) -> Result<()> {
    let Some(_instance) = InstanceGuard::acquire(INSTANCE_MUTEX) else {
        // Already running: show its settings window instead.
        if show_settings {
            win::post_to_tray(WM_RUSTKEY_SHOW_SETTINGS);
        }
        return Ok(());
    };
    // Migrate existing startup registrations to the background-only command.
    if win::autostart_enabled()
        && let Err(error) = win::set_autostart(true)
    {
        win::log(&format!("cannot update autostart: {error:#}"));
    }
    // SAFETY: called before any window is created.
    unsafe { SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2) };

    let hwnd = create_window()?;
    let settings = Settings::load();
    let mut processor = Processor::new(settings.config.clone());
    processor.set_macros(load_macros());
    let own_exe = std::env::current_exe()
        .ok()
        .and_then(|path| win::file_name_lower(&path));
    let typist = Typist::spawn()
        .inspect_err(|error| win::log(&format!("clipboard typing unavailable: {error:#}")))
        .ok();
    let host = Host {
        hwnd,
        processor,
        settings,
        tray: Tray::new(hwnd),
        own_exe,
        current_app: None,
        typist,
        foreground: null_mut(),
        foreground_remote: false,
        foreground_process: 0,
        exclusion_window: null_mut(),
        foreground_excluded: false,
        hook_window: null_mut(),
        hook_console: false,
    };
    host.refresh_tray();
    host.save();
    HOST.with(|cell| *cell.borrow_mut() = Some(host));

    let hooks = Hooks::install()?;
    HOOKS.with(|cell| *cell.borrow_mut() = Some(hooks));
    // SAFETY: `hwnd` is our window; both calls are balanced below.
    unsafe {
        WTSRegisterSessionNotification(hwnd, NOTIFY_FOR_THIS_SESSION);
        SetTimer(hwnd, HOOK_WATCHDOG_TIMER, HOOK_WATCHDOG_MS, None);
    }
    if with_host(|host| host.settings.typing_mode) == Some(TypingMode::Ime) {
        ime::check_for_update();
    }
    if show_settings {
        open_settings();
    }
    let mut message = MSG::default();
    // SAFETY: standard message loop with a valid MSG buffer.
    unsafe {
        while GetMessageW(&mut message, null_mut(), 0, 0) > 0 {
            TranslateMessage(&message);
            DispatchMessageW(&message);
        }
    }
    // SAFETY: undoing the registrations made above.
    unsafe {
        KillTimer(hwnd, HOOK_WATCHDOG_TIMER);
        WTSUnRegisterSessionNotification(hwnd);
    }
    HOOKS.with(|cell| cell.borrow_mut().take());
    HOST.with(|cell| cell.borrow_mut().take());
    Ok(())
}
