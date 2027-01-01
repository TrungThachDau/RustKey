//! The settings window, a WinUI 3 app built with `windows-reactor`.
//!
//! It runs in its own process (`rustkey.exe --settings`). Every change is
//! written to disk right away and the tray process is asked to reload.
//!
//! The layout follows the landing page preview: an icon rail on the left picks
//! one of three pages (typing, text shortcuts, more options), each page has a
//! large title with the Vietnamese / English switch, and a status bar sums up
//! the current mode.

use std::time::Duration;

use rustkey_engine::{Config, InputType, MacroTable, keys};
use windows_reactor::*;

use crate::apps::{self, App as ExecutableApp};
use crate::settings::{self, ClipboardMode, PasteKey, Settings, TypingMode};
use crate::win::{self, WM_RUSTKEY_RELOAD};

/// Title of the settings window (also used to find an existing window).
pub const WINDOW_TITLE: &str = "RustKey";
/// Project home page linked from the footer.
const REPOSITORY_URL: &str = env!("CARGO_PKG_REPOSITORY");

/// Client size in DIPs. The width is fixed; the window starts at the minimum
/// height and can be stretched taller (the content scrolls).
const WINDOW_SIZE: (f64, f64) = (760.0, 580.0);
/// The window can only get taller than this, never wider or narrower.
const MIN_WINDOW_HEIGHT: f64 = 520.0;
/// How often the settings file is checked for changes made by the tray.
const WATCH_INTERVAL: Duration = Duration::from_millis(400);

/// Boolean options shown as check boxes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Flag {
    FreeMark,
    CheckSpelling,
    ModernOrthography,
    QuickTelex,
    RestoreIfWrongSpelling,
    FixRecommendBrowser,
    UseMacro,
    UseMacroInEnglishMode,
    AutoCapsMacro,
    UpperCaseFirstChar,
    TempOffSpelling,
    TempOffEngine,
    AllowConsonantZfwj,
    QuickStartConsonant,
    QuickEndConsonant,
    SmartSwitch,
    HotkeyControl,
    HotkeyAlt,
    HotkeyShift,
    HotkeyMeta,
    HotkeyBeep,
}

macro_rules! flag_field {
    ($config:expr, $flag:expr, $($borrow:tt)+) => {
        match $flag {
            Flag::FreeMark => $($borrow)+ $config.free_mark,
            Flag::CheckSpelling => $($borrow)+ $config.check_spelling,
            Flag::ModernOrthography => $($borrow)+ $config.modern_orthography,
            Flag::QuickTelex => $($borrow)+ $config.quick_telex,
            Flag::RestoreIfWrongSpelling => $($borrow)+ $config.restore_if_wrong_spelling,
            Flag::FixRecommendBrowser => $($borrow)+ $config.fix_recommend_browser,
            Flag::UseMacro => $($borrow)+ $config.use_macro,
            Flag::UseMacroInEnglishMode => $($borrow)+ $config.use_macro_in_english_mode,
            Flag::AutoCapsMacro => $($borrow)+ $config.auto_caps_macro,
            Flag::UpperCaseFirstChar => $($borrow)+ $config.upper_case_first_char,
            Flag::TempOffSpelling => $($borrow)+ $config.temp_off_spelling,
            Flag::TempOffEngine => $($borrow)+ $config.temp_off_engine,
            Flag::AllowConsonantZfwj => $($borrow)+ $config.allow_consonant_zfwj,
            Flag::QuickStartConsonant => $($borrow)+ $config.quick_start_consonant,
            Flag::QuickEndConsonant => $($borrow)+ $config.quick_end_consonant,
            Flag::SmartSwitch => $($borrow)+ $config.smart_switch,
            Flag::HotkeyControl => $($borrow)+ $config.switch_hotkey.control,
            Flag::HotkeyAlt => $($borrow)+ $config.switch_hotkey.alt,
            Flag::HotkeyShift => $($borrow)+ $config.switch_hotkey.shift,
            Flag::HotkeyMeta => $($borrow)+ $config.switch_hotkey.meta,
            Flag::HotkeyBeep => $($borrow)+ $config.switch_hotkey.beep,
        }
    };
}

impl Flag {
    pub fn get(self, config: &Config) -> bool {
        *flag_field!(config, self, &)
    }

    pub fn set(self, config: &mut Config, value: bool) {
        *flag_field!(config, self, &mut) = value;
    }
}

/// Keys that can complete the switch hotkey: none, Space, A-Z, 0-9.
fn hotkey_keys() -> Vec<Option<u16>> {
    let mut list = vec![None, Some(keys::KEY_SPACE)];
    list.extend((0..26).map(|i| Some(keys::KEY_A + i)));
    list.extend((0..10).map(|i| Some(keys::KEY_0 + i)));
    list
}

fn hotkey_key_name(key: Option<u16>) -> String {
    match key {
        None => "(không)".to_owned(),
        Some(keys::KEY_SPACE) => "Space".to_owned(),
        Some(key) => char::from_u32(u32::from(key)).map_or_else(|| format!("0x{key:02X}"), String::from),
    }
}

/// Pages picked from the icon rail.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Page {
    Typing,
    Macros,
    Advanced,
}

impl Page {
    const ALL: [Self; 3] = [Self::Typing, Self::Macros, Self::Advanced];

    fn glyph(self) -> &'static str {
        match self {
            Self::Typing => glyph::KEYBOARD,
            Self::Macros => glyph::LIGHTNING,
            Self::Advanced => glyph::SLIDERS,
        }
    }

    fn label(self) -> &'static str {
        match self {
            Self::Typing => "Gõ",
            Self::Macros => "Gõ tắt",
            Self::Advanced => "Tuỳ chỉnh",
        }
    }

    /// Title and subtitle shown at the top of the page.
    fn heading(self) -> (&'static str, &'static str) {
        match self {
            Self::Typing => ("RustKey", ""),
            Self::Macros => ("Gõ tắt", ""),
            Self::Advanced => ("Tuỳ chỉnh", ""),
        }
    }
}

/// Self-drawn buttons, identified for their hover state.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Target {
    Page(Page),
    Language(bool),
    TypingMode(bool),
    InputType(usize),
    Flag(Flag),
    Autostart,
    SaveMacro,
    RemoveMacro,
    Reset,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ExclusionTarget {
    All,
    Ime,
}

#[derive(Debug, Clone)]
pub enum Message {
    Page(Page),
    ColorScheme(ColorScheme),
    Vietnamese(bool),
    /// `settings.json` was changed (e.g. the language was switched by hotkey).
    SettingsChanged,
    Flag(Flag, bool),
    InputType(Option<usize>),
    HotkeyKey(Option<usize>),
    ClipboardMode(Option<usize>),
    PasteKey(Option<usize>),
    Autostart(bool),
    /// `true` types through the text service (IME), `false` through the hook.
    TypingIme(bool),
    ResetDefaults,
    MacroSelected(Option<usize>),
    MacroText(String),
    MacroContent(String),
    SaveMacro,
    SelectSavedMacro(String),
    RemoveMacro,
    ScanApps,
    AppsLoaded(Result<Vec<ExecutableApp>, String>),
    SelectApp(ExclusionTarget, Option<usize>),
    AddSelectedApp(ExclusionTarget),
    BrowseExe(ExclusionTarget),
    ExePicked(ExclusionTarget, Result<Option<ExecutableApp>, String>),
    RemoveExcludedApp(ExclusionTarget, String),
    DismissError,
    /// The pointer entered (`true`) or left a self-drawn button.
    Hover(Target, bool),
}

/// Parent supplied input: the window icon path.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SettingsInput {
    pub icon: Option<&'static str>,
}

pub struct SettingsWindow {
    page: Page,
    /// Self-drawn button under the pointer, for its hover color.
    hovered: Option<Target>,
    dark: bool,
    settings: Settings,
    macros: MacroTable,
    autostart: bool,
    macro_text: String,
    macro_content: String,
    selected_macro: Option<usize>,
    pending_macro_selection: Option<String>,
    available_apps: Option<Vec<ExecutableApp>>,
    scanning_apps: bool,
    selected_app: Option<usize>,
    selected_ime_app: Option<usize>,
    picking_exe: bool,
    error: Option<String>,
}

impl SettingsWindow {
    fn report<E: std::fmt::Display>(&mut self, result: Result<(), E>) {
        if let Err(error) = result {
            self.error = Some(error.to_string());
        }
    }

    /// Reads the latest settings (the tray may have changed the language or
    /// the per-application memory), applies `change` and saves.
    fn change_settings(&mut self, change: impl FnOnce(&mut Settings)) {
        let mut latest = Settings::load();
        change(&mut latest);
        match latest.save() {
            Ok(()) => {
                self.settings = latest;
                win::post_to_tray(WM_RUSTKEY_RELOAD);
            }
            Err(error) => self.error = Some(format!("{error:#}")),
        }
    }

    fn change_config(&mut self, change: impl FnOnce(&mut Config)) {
        self.change_settings(|settings| change(&mut settings.config));
    }

    fn save_macros(&mut self) {
        let result = settings::save_macros(&self.macros);
        self.report(result.map_err(|e| format!("{e:#}")));
        win::post_to_tray(WM_RUSTKEY_RELOAD);
    }

    fn scan_apps(&mut self, context: &ComponentContext<Self>) {
        self.scanning_apps = true;
        self.selected_app = None;
        self.selected_ime_app = None;
        context.spawn_background(|_| {
            Message::AppsLoaded(apps::discover().map_err(|e| format!("{e:#}")))
        });
    }

    fn selected_app(&self, target: ExclusionTarget) -> Option<&ExecutableApp> {
        let index = match target {
            ExclusionTarget::All => self.selected_app,
            ExclusionTarget::Ime => self.selected_ime_app,
        }?;
        self.available_apps.as_ref()?.get(index)
    }

    fn exclude_app(&mut self, target: ExclusionTarget, app: ExecutableApp) {
        self.change_settings(|settings| {
            let excluded = match target {
                ExclusionTarget::All => &mut settings.excluded_apps,
                ExclusionTarget::Ime => &mut settings.ime_excluded_apps,
            };
            excluded
                .entry(app.path.to_lowercase())
                .or_insert(app.name);
        });
    }

    /// Sends [`Message::SettingsChanged`] once `settings.json` is modified, so
    /// the window follows changes made by the tray while it is open.
    fn watch_settings(context: &ComponentContext<Self>) {
        let since = settings::settings_modified();
        context.spawn_background(move |cancel| {
            while !cancel.is_cancelled() && settings::settings_modified() == since {
                std::thread::sleep(WATCH_INTERVAL);
            }
            Message::SettingsChanged
        });
    }
}

impl Component for SettingsWindow {
    type Input = SettingsInput;
    type Message = Message;

    fn create(_input: &SettingsInput, context: &ComponentContext<Self>) -> Self {
        Self::watch_settings(context);
        let settings = Settings::load();
        let macros = settings::load_macros();
        Self {
            page: Page::Typing,
            hovered: None,
            dark: false,
            settings,
            macros,
            autostart: win::autostart_enabled(),
            macro_text: String::new(),
            macro_content: String::new(),
            selected_macro: None,
            pending_macro_selection: None,
            available_apps: None,
            scanning_apps: false,
            selected_app: None,
            selected_ime_app: None,
            picking_exe: false,
            error: None,
        }
    }

    fn update(&mut self, message: Message, context: &ComponentContext<Self>) {
        match message {
            Message::Page(page) => {
                self.page = page;
                if page == Page::Advanced && self.available_apps.is_none() && !self.scanning_apps {
                    self.scan_apps(context);
                }
            }
            Message::Hover(key, true) => self.hovered = Some(key),
            Message::Hover(key, false) => {
                if self.hovered == Some(key) {
                    self.hovered = None;
                }
            }
            Message::ColorScheme(scheme) => self.dark = scheme == ColorScheme::Dark,
            Message::Vietnamese(value) => {
                if value != self.settings.config.vietnamese {
                    self.change_config(|config| config.vietnamese = value);
                }
            }
            Message::SettingsChanged => {
                self.settings = Settings::load();
                Self::watch_settings(context);
            }
            Message::Flag(flag, value) => {
                if flag.get(&self.settings.config) != value {
                    self.change_config(|config| flag.set(config, value));
                }
            }
            Message::InputType(index) => {
                if let Some(&input_type) = index.and_then(|i| InputType::ALL.get(i))
                    && input_type != self.settings.config.input_type
                {
                    self.change_config(|config| config.input_type = input_type);
                }
            }
            Message::HotkeyKey(index) => {
                if let Some(key) = index.and_then(|i| hotkey_keys().get(i).copied())
                    && key != self.settings.config.switch_hotkey.key
                {
                    self.change_config(|config| config.switch_hotkey.key = key);
                }
            }
            Message::ClipboardMode(index) => {
                if let Some(&mode) = index.and_then(|i| ClipboardMode::ALL.get(i))
                    && mode != self.settings.clipboard.mode
                {
                    self.change_settings(|settings| settings.clipboard.mode = mode);
                }
            }
            Message::PasteKey(index) => {
                if let Some(&key) = index.and_then(|i| PasteKey::ALL.get(i))
                    && key != self.settings.clipboard.paste_key
                {
                    self.change_settings(|settings| settings.clipboard.paste_key = key);
                }
            }
            Message::Autostart(enable) => {
                if enable != self.autostart {
                    let result = win::set_autostart(enable).map_err(|e| format!("{e:#}"));
                    self.report(result);
                    self.autostart = win::autostart_enabled();
                }
            }
            Message::TypingIme(ime) => {
                let mode = if ime { TypingMode::Ime } else { TypingMode::Hook };
                if ime && !crate::ime::installed() {
                    crate::ime::ensure_installed();
                }
                if mode != self.settings.typing_mode {
                    self.change_settings(|settings| settings.typing_mode = mode);
                }
            }
            Message::ResetDefaults => {
                self.change_settings(|settings| {
                    let vietnamese = settings.config.vietnamese;
                    settings.config = Config::default();
                    settings.config.vietnamese = vietnamese;
                    settings.clipboard = Default::default();
                });
            }
            Message::MacroSelected(index) => {
                self.selected_macro = index;
                if let Some(entry) = index.and_then(|i| self.macros.iter().nth(i)) {
                    self.macro_text = entry.text.clone();
                    self.macro_content = entry.content.clone();
                }
            }
            Message::MacroText(text) => self.macro_text = text,
            Message::MacroContent(text) => self.macro_content = text,
            Message::SaveMacro => {
                let text = self.macro_text.trim().to_owned();
                match self.macros.add(&text, &self.macro_content) {
                    Ok(()) => {
                        self.selected_macro = None;
                        self.pending_macro_selection = Some(text);
                        self.save_macros();
                    }
                    Err(error) => self.error = Some(error.to_string()),
                }
            }
            Message::SelectSavedMacro(text) => {
                if self.pending_macro_selection.as_ref() == Some(&text) {
                    self.selected_macro = self.macros.iter().position(|entry| entry.text == text);
                    self.pending_macro_selection = None;
                }
            }
            Message::RemoveMacro => {
                if self.macros.remove(self.macro_text.trim()) {
                    self.selected_macro = None;
                    self.pending_macro_selection = None;
                    self.macro_text.clear();
                    self.macro_content.clear();
                    self.save_macros();
                }
            }
            Message::ScanApps if !self.scanning_apps => self.scan_apps(context),
            Message::ScanApps => {}
            Message::AppsLoaded(result) => {
                self.scanning_apps = false;
                match result {
                    Ok(apps) => self.available_apps = Some(apps),
                    Err(error) => self.error = Some(error),
                }
            }
            Message::SelectApp(target, index) => match target {
                ExclusionTarget::All => self.selected_app = index,
                ExclusionTarget::Ime => self.selected_ime_app = index,
            },
            Message::AddSelectedApp(target) => {
                if let Some(app) = self.selected_app(target).cloned() {
                    self.exclude_app(target, app);
                }
            }
            Message::BrowseExe(target) if !self.picking_exe => {
                self.picking_exe = true;
                // SAFETY: the active window on the UI thread owns the dialog.
                let owner = unsafe { windows_sys::Win32::UI::Input::KeyboardAndMouse::GetActiveWindow() };
                let owner = owner as isize;
                context.spawn_background(move |_| {
                    Message::ExePicked(
                        target,
                        apps::pick_executable(owner).map_err(|e| format!("{e:#}")),
                    )
                });
            }
            Message::BrowseExe(_) => {}
            Message::ExePicked(target, result) => {
                self.picking_exe = false;
                match result {
                    Ok(Some(app)) => self.exclude_app(target, app),
                    Ok(None) => {}
                    Err(error) => self.error = Some(error),
                }
            }
            Message::RemoveExcludedApp(target, path) => self.change_settings(|settings| {
                match target {
                    ExclusionTarget::All => &mut settings.excluded_apps,
                    ExclusionTarget::Ime => &mut settings.ime_excluded_apps,
                }
                .remove(&path);
            }),
            Message::DismissError => self.error = None,
        }
    }

    fn view(&self, input: &SettingsInput, context: &mut ViewContext<Self>) -> View {
        let selection = self.pending_macro_selection.clone();
        let sender = context.sender();
        // WinUI rejects an index until the new ListView items have been published.
        context.use_effect("select-saved-macro", selection.clone(), move || {
            if let Some(text) = selection {
                sender.send(Message::SelectSavedMacro(text));
            }
            None
        });
        let color_scheme = context.callback(Message::ColorScheme);
        context.on_color_scheme(color_scheme);
        context.window_title(WINDOW_TITLE);
        let mut visuals = WindowVisuals::new()
            .client_size(WINDOW_SIZE.0, WINDOW_SIZE.1)
            .constraints(WindowConstraints {
                min_width: Some(WINDOW_SIZE.0),
                min_height: Some(MIN_WINDOW_HEIGHT),
                max_width: Some(WINDOW_SIZE.0),
                max_height: None,
            })
            .backdrop(WindowBackdrop::Mica);
        if let Some(icon) = input.icon {
            visuals = visuals.icon(icon);
        }
        context.window_visuals(visuals);

        let rail = StackPanel::new()
            .spacing(8.0)
            .margin(Thickness::new(14.0, 18.0, 14.0, 18.0))
            .children(Page::ALL.map(|page| self.nav_button(context, page)));

        let page = match self.page {
            Page::Typing => self.typing_page(context),
            Page::Macros => self.macros_page(context),
            Page::Advanced => self.advanced_page(context),
        };
        let content = StackPanel::new()
            .margin(Thickness::new(32.0, 24.0, 32.0, 28.0))
            .children((self.error_bar(context), self.header(context), page));
        let body = Grid::new()
            .rows([GridLength::STAR, GridLength::Auto])
            .children((
                cell(0, 0, ScrollViewer::new().content(content)),
                cell(1, 0, self.status_bar()),
            ));
        let main = Border::new()
            .background(ThemeBrush::CardBackground)
            .border_brush(ThemeBrush::CardStroke)
            .border_thickness(Thickness::new(1.0, 1.0, 0.0, 0.0))
            .corner_radius(CornerRadius::new(12.0, 0.0, 0.0, 0.0))
            .content(body);

        Grid::new()
            .columns([GridLength::Auto, GridLength::STAR])
            .children((cell(0, 0, rail), cell(0, 1, main)))
    }
}

// ---------------------------------------------------------------------------
// Building blocks
// ---------------------------------------------------------------------------

/// Brand colors of the window, matching the landing page.
#[derive(Debug, Clone, Copy)]
struct Palette {
    accent: Color,
    accent_text: Color,
    on_accent: Color,
    accent_soft: Color,
    accent_soft_hover: Color,
    accent_line: Color,
    surface: Color,
    surface_hover: Color,
    line: Color,
    muted: Color,
    hover: Color,
}

impl Palette {
    const LIGHT: Self = Self {
        accent: Color::rgb(0x76, 0x50, 0xE5),
        accent_text: Color::rgb(0x62, 0x3C, 0xD6),
        on_accent: Color::rgb(0xFF, 0xFF, 0xFF),
        accent_soft: Color::rgb(0xEF, 0xEA, 0xFE),
        accent_soft_hover: Color::rgb(0xE5, 0xDD, 0xFD),
        accent_line: Color::rgb(0x9B, 0x80, 0xF0),
        surface: Color::rgb(0xFF, 0xFF, 0xFF),
        surface_hover: Color::rgb(0xF8, 0xF6, 0xFF),
        line: Color::rgb(0xE6, 0xE3, 0xEF),
        muted: Color::rgb(0x6E, 0x6A, 0x85),
        hover: Color::argb(0x14, 0x76, 0x50, 0xE5),
    };

    const DARK: Self = Self {
        accent: Color::rgb(0x84, 0x63, 0xF0),
        accent_text: Color::rgb(0xCB, 0xBD, 0xFF),
        on_accent: Color::rgb(0xFF, 0xFF, 0xFF),
        accent_soft: Color::rgb(0x34, 0x2B, 0x58),
        accent_soft_hover: Color::rgb(0x3E, 0x33, 0x68),
        accent_line: Color::rgb(0x8B, 0x6C, 0xF0),
        surface: Color::rgb(0x2C, 0x2C, 0x33),
        surface_hover: Color::rgb(0x35, 0x35, 0x3D),
        line: Color::rgb(0x3D, 0x3B, 0x48),
        muted: Color::rgb(0xA9, 0xA5, 0xBD),
        hover: Color::argb(0x1A, 0xFF, 0xFF, 0xFF),
    };
}

/// Colors and shape of a self-drawn button.
#[derive(Debug, Clone, Copy)]
struct Look {
    background: Color,
    hover: Color,
    border: Color,
    radius: f64,
}

impl Look {
    const fn new(background: Color, hover: Color, border: Color, radius: f64) -> Self {
        Self { background, hover, border, radius }
    }
}

/// Text with an explicit color: a `Border` passes no foreground down.
fn label(text: &str, size: f64, weight: FontWeight, color: Color) -> TextBlock {
    TextBlock::new()
        .text(text)
        .font_size(size)
        .font_weight(weight)
        .foreground(color)
        .horizontal_alignment(HorizontalAlignment::Center)
        .vertical_alignment(VerticalAlignment::Center)
}
/// Places `content` in a grid cell.
fn cell(row: i32, column: i32, content: impl Into<View>) -> View {
    Border::new().grid_row(row).grid_column(column).content(content)
}

fn caption(text: &str) -> TextBlock {
    TextBlock::new().text(text).font_size(12.0).opacity(0.7)
}

/// Text that wraps instead of being clipped when its column gets narrow.
fn wrapping(text: &str) -> TextBlock {
    TextBlock::new().text(text).text_wrapping(TextWrapping::WrapWholeWords)
}

fn link(text: &str, uri: &str) -> View {
    match HyperlinkButton::new().navigate_uri(uri) {
        Ok(button) => button.content(text),
        Err(_) => TextBlock::new().text(uri).into(),
    }
}

/// Glyphs of the Segoe Fluent Icons font.
mod glyph {
    pub const KEYBOARD: &str = "\u{E765}";
    pub const LIGHTNING: &str = "\u{E945}";
    pub const SLIDERS: &str = "\u{E9E9}";
    pub const SWITCH: &str = "\u{E8AB}";
    pub const POWER: &str = "\u{E7E8}";
    pub const VOLUME: &str = "\u{E767}";
    pub const PASTE: &str = "\u{E77F}";
    pub const FONT: &str = "\u{E8D2}";
}

impl SettingsWindow {
    fn palette(&self) -> Palette {
        if self.dark { Palette::DARK } else { Palette::LIGHT }
    }

    /// A rounded `Border` that acts as a button. WinUI buttons are not used
    /// because their template ignores the corner radius and hover colors.
    fn pressable(&self, context: &ViewContext<Self>, target: Target, look: Look, enabled: bool, message: Message) -> Border {
        let hovered = enabled && self.hovered == Some(target);
        let border = Border::new()
            .background(if hovered { look.hover } else { look.background })
            .border_brush(look.border)
            .border_thickness(1.0)
            .corner_radius(look.radius)
            .opacity(if enabled { 1.0 } else { 0.45 });
        if !enabled {
            return border;
        }
        border
            .on_pointer_entered(context.callback(move |_| Message::Hover(target, true)))
            .on_pointer_exited(context.callback(move |_| Message::Hover(target, false)))
            .on_pointer_released(context.callback(move |_| message.clone()))
    }

    fn nav_button(&self, context: &ViewContext<Self>, page: Page) -> View {
        let p = self.palette();
        let selected = self.page == page;
        let look = if selected {
            Look::new(p.accent_soft, p.accent_soft_hover, p.accent_soft, 12.0)
        } else {
            Look::new(Color::transparent(), p.hover, Color::transparent(), 12.0)
        };
        self.pressable(context, Target::Page(page), look, true, Message::Page(page))
            .width(46.0)
            .height(46.0)
            .automation_name(page.label())
            .content(
                FontIcon::new()
                    .glyph(page.glyph())
                    .opacity(if selected { 1.0 } else { 0.6 })
                    .horizontal_alignment(HorizontalAlignment::Center)
                    .vertical_alignment(VerticalAlignment::Center),
            )
            .tooltip(page.label())
    }

    /// Big page title with the typing and language switches on the right.
    fn header(&self, context: &ViewContext<Self>) -> View {
        let (title, subtitle) = self.page.heading();
        let text = StackPanel::new().spacing(6.0).children((
            wrapping(title)
                .font_size(28.0)
                .font_weight(FontWeight::BOLD)
                .automation_heading_level(AutomationHeadingLevel::Level1),
            wrapping(subtitle).font_size(13.0).foreground(self.palette().muted),
        ));
        Grid::new()
            .columns([GridLength::STAR, GridLength::Auto])
            .column_spacing(16.0)
            .margin(Thickness::new(0.0, 0.0, 0.0, 8.0))
            .children((
                cell(0, 0, text),
                cell(
                    0,
                    1,
                    StackPanel::new()
                        .orientation(Orientation::Horizontal)
                        .spacing(8.0)
                        .vertical_alignment(VerticalAlignment::Top)
                        .children((
                            self.typing_mode_switch(context),
                            self.language_switch(context),
                        )),
                ),
            ))
    }

    fn typing_mode_switch(&self, context: &ViewContext<Self>) -> View {
        Border::new()
            .background(self.palette().accent_soft)
            .corner_radius(10.0)
            .padding(4.0)
            .content(
                StackPanel::new()
                    .orientation(Orientation::Horizontal)
                    .spacing(2.0)
                    .children((
                        self.typing_mode_segment(context, "IME", "Gõ qua bộ gõ Windows", true),
                        self.typing_mode_segment(context, "Hook", "Gõ qua keyboard hook", false),
                    )),
            )
    }

    fn typing_mode_segment(
        &self,
        context: &ViewContext<Self>,
        text: &str,
        name: &str,
        ime: bool,
    ) -> View {
        let p = self.palette();
        let active_ime =
            self.settings.typing_mode == TypingMode::Ime && crate::ime::installed();
        let selected = active_ime == ime;
        let (look, color) = if selected {
            (Look::new(p.accent, p.accent, p.accent, 7.0), p.on_accent)
        } else {
            (
                Look::new(
                    Color::transparent(),
                    p.accent_soft_hover,
                    Color::transparent(),
                    7.0,
                ),
                p.accent_text,
            )
        };
        self.pressable(
            context,
            Target::TypingMode(ime),
            look,
            true,
            Message::TypingIme(ime),
        )
        .width(52.0)
        .height(32.0)
        .automation_name(name)
        .content(label(text, 12.0, FontWeight::SEMI_BOLD, color))
        .tooltip(name)
    }

    fn language_switch(&self, context: &ViewContext<Self>) -> View {
        Border::new()
            .background(self.palette().accent_soft)
            .corner_radius(10.0)
            .padding(4.0)
            .vertical_alignment(VerticalAlignment::Top)
            .content(StackPanel::new().orientation(Orientation::Horizontal).spacing(2.0).children((
                self.segment(context, "VI", "Tiếng Việt", true),
                self.segment(context, "EN", "Tiếng Anh", false),
            )))
    }

    fn segment(&self, context: &ViewContext<Self>, text: &str, name: &str, vietnamese: bool) -> View {
        let p = self.palette();
        let selected = self.settings.config.vietnamese == vietnamese;
        let (look, color) = if selected {
            (Look::new(p.accent, p.accent, p.accent, 7.0), p.on_accent)
        } else {
            (Look::new(Color::transparent(), p.accent_soft_hover, Color::transparent(), 7.0), p.accent_text)
        };
        self.pressable(context, Target::Language(vietnamese), look, true, Message::Vietnamese(vietnamese))
            .width(46.0)
            .height(32.0)
            .automation_name(name)
            .content(label(text, 13.0, FontWeight::SEMI_BOLD, color))
            .tooltip(name)
    }

    /// Small upper case label above a group of rows.
    fn section(&self, text: &str) -> View {
        TextBlock::new()
            .text(text)
            .font_size(11.0)
            .font_weight(FontWeight::SEMI_BOLD)
            .foreground(self.palette().muted)
            .margin(Thickness::new(2.0, 24.0, 0.0, 6.0))
            .into()
    }

    /// A settings line: optional icon, title, explanation and a control.
    fn row(&self, icon: Option<&str>, title: &str, detail: &str, enabled: bool, control: View) -> View {
        let icon: View = match icon {
            Some(glyph) => FontIcon::new()
                .glyph(glyph)
                .opacity(0.7)
                .vertical_alignment(VerticalAlignment::Center)
                .margin(Thickness::new(2.0, 0.0, 16.0, 0.0))
                .into(),
            None => View::empty(),
        };
        let text = StackPanel::new()
            .spacing(2.0)
            .vertical_alignment(VerticalAlignment::Center)
            .children((
                wrapping(title).font_size(14.0),
                wrapping(detail).font_size(12.0).foreground(self.palette().muted),
            ));
        Border::new()
            .padding(Thickness::xy(2.0, 11.0))
            .border_thickness(Thickness::new(0.0, 0.0, 0.0, 1.0))
            .border_brush(self.palette().line)
            .opacity(if enabled { 1.0 } else { 0.5 })
            .content(
                Grid::new()
                    .columns([GridLength::Auto, GridLength::STAR, GridLength::Auto])
                    .children((
                        cell(0, 0, icon),
                        cell(0, 1, text),
                        Border::new()
                            .grid_column(2)
                            .margin(Thickness::new(16.0, 0.0, 0.0, 0.0))
                            .vertical_alignment(VerticalAlignment::Center)
                            .content(control),
                    )),
            )
    }

    /// A purple on / off switch sending `message` when clicked.
    fn switch(
        &self,
        context: &ViewContext<Self>,
        target: Target,
        on: bool,
        enabled: bool,
        name: &str,
        message: Message,
    ) -> View {
        let p = self.palette();
        let look = if on {
            Look::new(p.accent, p.accent_line, p.accent, 12.0)
        } else {
            Look::new(Color::transparent(), p.hover, p.muted, 12.0)
        };
        let knob = Ellipse::new()
            .width(12.0)
            .height(12.0)
            .fill(if on { p.on_accent } else { p.muted })
            .horizontal_alignment(if on { HorizontalAlignment::Right } else { HorizontalAlignment::Left })
            .vertical_alignment(VerticalAlignment::Center)
            .margin(Thickness::xy(4.0, 0.0));
        self.pressable(context, target, look, enabled, message)
            .border_thickness(1.5)
            .width(44.0)
            .height(24.0)
            .automation_name(format!("{name}: {}", if on { "bật" } else { "tắt" }))
            .content(knob)
    }

    fn flag_row(
        &self,
        context: &ViewContext<Self>,
        icon: Option<&str>,
        flag: Flag,
        title: &str,
        detail: &str,
        enabled: bool,
    ) -> View {
        let on = flag.get(&self.settings.config);
        let control = self.switch(context, Target::Flag(flag), on, enabled, title, Message::Flag(flag, !on));
        self.row(icon, title, detail, enabled, control)
    }

    /// A big selectable card for an input method.
    fn input_card(&self, context: &ViewContext<Self>, index: usize) -> View {
        let p = self.palette();
        let input_type = InputType::ALL[index];
        let selected = input_type == self.settings.config.input_type;
        let (look, color) = if selected {
            (Look::new(p.accent_soft, p.accent_soft_hover, p.accent_line, 12.0), p.accent_text)
        } else {
            (Look::new(p.surface, p.surface_hover, p.line, 12.0), p.muted)
        };
        let check: View = if selected {
            Grid::new()
                .width(22.0)
                .height(22.0)
                .children((
                    Ellipse::new().fill(p.accent),
                    label("\u{2713}", 13.0, FontWeight::BOLD, p.on_accent),
                ))
        } else {
            View::empty()
        };
        let content = Grid::new()
            .columns([GridLength::Auto, GridLength::STAR, GridLength::Auto])
            .column_spacing(14.0)
            .children((
                cell(
                    0,
                    0,
                    FontIcon::new()
                        .glyph(glyph::KEYBOARD)
                        .opacity(if selected { 0.9 } else { 0.55 })
                        .vertical_alignment(VerticalAlignment::Center),
                ),
                cell(
                    0,
                    1,
                    label(
                        input_type.name(),
                        15.0,
                        if selected { FontWeight::SEMI_BOLD } else { FontWeight::NORMAL },
                        color,
                    )
                    .horizontal_alignment(HorizontalAlignment::Left),
                ),
                cell(0, 2, check),
            ));
        self.pressable(
            context,
            Target::InputType(index),
            look,
            true,
            Message::InputType(Some(index)),
        )
        .height(58.0)
        .padding(Thickness::xy(18.0, 0.0))
        .automation_name(format!("Kiểu gõ {}", input_type.name()))
        .content(content)
    }

    fn input_cards(&self, context: &ViewContext<Self>) -> View {
        let cards: [View; InputType::ALL.len()] =
            std::array::from_fn(|i| cell((i / 2) as i32, (i % 2) as i32, self.input_card(context, i)));
        Grid::new()
            .columns([GridLength::STAR, GridLength::STAR])
            .rows([GridLength::Auto, GridLength::Auto])
            .column_spacing(12.0)
            .row_spacing(12.0)
            .margin(Thickness::new(0.0, 0.0, 0.0, 8.0))
            .children(cards)
    }

    /// A key cap that toggles one modifier of the switch hotkey.
    fn modifier(&self, context: &ViewContext<Self>, flag: Flag, text: &str) -> View {
        let p = self.palette();
        let on = flag.get(&self.settings.config);
        let (look, color) = if on {
            (Look::new(p.accent_soft, p.accent_soft_hover, p.accent_line, 8.0), p.accent_text)
        } else {
            (Look::new(p.surface, p.surface_hover, p.line, 8.0), p.muted)
        };
        self.pressable(context, Target::Flag(flag), look, true, Message::Flag(flag, !on))
            .height(32.0)
            .padding(Thickness::xy(12.0, 0.0))
            .automation_name(format!("{text}: {}", if on { "bật" } else { "tắt" }))
            .content(label(text, 12.0, FontWeight::SEMI_BOLD, color))
    }
    fn hotkey_row(&self, context: &ViewContext<Self>) -> View {
        let keys = hotkey_keys();
        let combo = StackPanel::new()
            .orientation(Orientation::Horizontal)
            .spacing(4.0)
            .children((
                self.modifier(context, Flag::HotkeyControl, "Ctrl"),
                self.modifier(context, Flag::HotkeyAlt, "Alt"),
                self.modifier(context, Flag::HotkeyShift, "Shift"),
                self.modifier(context, Flag::HotkeyMeta, "Win"),
                TextBlock::new()
                    .text("+")
                    .opacity(0.6)
                    .vertical_alignment(VerticalAlignment::Center)
                    .margin(Thickness::xy(4.0, 0.0)),
                ComboBox::new()
                    .items_source(keys.iter().map(|key| hotkey_key_name(*key)))
                    .selected_index(keys.iter().position(|key| *key == self.settings.config.switch_hotkey.key))
                    .on_selection_changed(context.callback(Message::HotkeyKey))
                    .vertical_alignment(VerticalAlignment::Center)
                    .min_width(0.0)
                    .width(104.0)
                    .automation_name("Phím chuyển"),
            ));
        self.row(
            Some(glyph::SWITCH),
            "Phím chuyển Việt / Anh",
            "Bấm tổ hợp này để đổi ngôn ngữ, trừ trong ứng dụng đã loại trừ.",
            true,
            combo,
        )
    }

    fn typing_page(&self, context: &ViewContext<Self>) -> View {
        StackPanel::new().children((
            self.section("KIỂU GÕ"),
            self.input_cards(context),
            self.flag_row(
                context,
                Some(glyph::LIGHTNING),
                Flag::SmartSwitch,
                "Chuyển thông minh",
                "Tự nhớ Việt / Anh cho từng ứng dụng bạn dùng.",
                true,
            ),
            self.hotkey_row(context),
            self.section("ĐẶT DẤU & GÕ NHANH"),
            StackPanel::new().children((
                self.flag_row(context, None, Flag::ModernOrthography, "Đặt dấu kiểu mới", "oà, uý thay vì òa, úy.", true),
                self.flag_row(context, None, Flag::FreeMark, "Bỏ dấu tự do", "Gõ dấu ở bất kỳ vị trí nào trong từ.", true),
                self.flag_row(
                    context,
                    None,
                    Flag::QuickTelex,
                    "Gõ nhanh",
                    "cc → ch, gg → gi, kk → kh, nn → ng, qq → qu, pp → ph, tt → th.",
                    true,
                ),
                self.flag_row(context, None, Flag::QuickStartConsonant, "Phụ âm đầu nhanh", "f → ph, j → gi, w → qu.", true),
                self.flag_row(context, None, Flag::QuickEndConsonant, "Phụ âm cuối nhanh", "g → ng, h → nh, k → ch.", true),
                self.flag_row(
                    context,
                    None,
                    Flag::UpperCaseFirstChar,
                    "Viết hoa đầu câu",
                    "Tự viết hoa sau dấu . ? ! và Enter.",
                    true,
                ),
            )),
        ))
    }

    fn macros_page(&self, context: &ViewContext<Self>) -> View {
        let use_macro = self.settings.config.use_macro;
        let p = self.palette();

        let editor = Grid::new()
            .columns([GridLength::Star(1.0), GridLength::Star(2.0), GridLength::Auto, GridLength::Auto])
            .column_spacing(8.0)
            .margin(Thickness::new(0.0, 0.0, 0.0, 10.0))
            .children((
                TextBox::new()
                    .grid_column(0)
                    .min_width(0.0)
                    .text(self.macro_text.clone())
                    .placeholder_text("Viết tắt")
                    .on_text_changed(context.callback(Message::MacroText)),
                TextBox::new()
                    .grid_column(1)
                    .min_width(0.0)
                    .text(self.macro_content.clone())
                    .placeholder_text("Nội dung")
                    .on_text_changed(context.callback(Message::MacroContent)),
                self.pressable(
                    context,
                    Target::SaveMacro,
                    Look::new(p.accent, p.accent_line, p.accent, 8.0),
                    !self.macro_text.trim().is_empty(),
                    Message::SaveMacro,
                )
                .grid_column(2)
                .height(32.0)
                .padding(Thickness::xy(18.0, 0.0))
                .content(label("Lưu", 13.0, FontWeight::SEMI_BOLD, p.on_accent)),
                self.pressable(
                    context,
                    Target::RemoveMacro,
                    Look::new(p.surface, p.surface_hover, p.line, 8.0),
                    self.macros.contains(self.macro_text.trim()),
                    Message::RemoveMacro,
                )
                .grid_column(3)
                .height(32.0)
                .padding(Thickness::xy(16.0, 0.0))
                .content(label("Xoá", 13.0, FontWeight::NORMAL, p.muted)),
            ));

        let rows = self.macros.iter().map(|entry| {
            (
                entry.text.clone(),
                ListViewItem::new().tag(entry.text.clone()).content(
                    Grid::new()
                        .columns([GridLength::Pixel(110.0), GridLength::STAR])
                        .column_spacing(8.0)
                        .children((
                            TextBlock::new()
                                .text(entry.text.clone())
                                .font_weight(FontWeight::SEMI_BOLD)
                                .text_trimming(TextTrimming::CharacterEllipsis)
                                .grid_column(0),
                            TextBlock::new()
                                .text(entry.content.clone())
                                .text_trimming(TextTrimming::CharacterEllipsis)
                                .grid_column(1),
                        )),
                ),
            )
        });
        let list: View = if self.macros.is_empty() {
            caption("Chưa có từ gõ tắt nào. Thêm một từ ở trên nhé.")
                .margin(Thickness::uniform(8.0))
                .into()
        } else {
            ListView::new()
                .selection_mode(ListViewSelectionMode::Single)
                .selected_index(self.selected_macro)
                .on_selection_changed(context.callback(Message::MacroSelected))
                .max_height(240.0)
                .collection_slot(ListViewSlot::Items, rows)
        };
        let list = Border::new()
            .padding(4.0)
            .corner_radius(12.0)
            .border_thickness(1.0)
            .background(p.surface)
            .border_brush(p.line)
            .content(list);

        StackPanel::new().children((
            self.section("TUỲ CHỌN"),
            self.flag_row(
                context,
                Some(glyph::LIGHTNING),
                Flag::UseMacro,
                "Bật gõ tắt",
                "Tự thay từ viết tắt khi bạn gõ dấu cách.",
                true,
            ),
            self.flag_row(
                context,
                None,
                Flag::UseMacroInEnglishMode,
                "Gõ tắt cả khi ở chế độ tiếng Anh",
                "Vẫn thay từ viết tắt khi đang tắt tiếng Việt.",
                use_macro,
            ),
            self.flag_row(
                context,
                None,
                Flag::AutoCapsMacro,
                "Tự viết hoa theo từ viết tắt",
                "vn → Việt Nam, Vn → Việt Nam, VN → VIỆT NAM.",
                use_macro,
            ),
            self.section(&format!("DANH SÁCH GÕ TẮT ({})", self.macros.len())),
            editor,
            list,
        ))
    }

    fn advanced_page(&self, context: &ViewContext<Self>) -> View {
        let spelling = self.settings.config.check_spelling;
        let p = self.palette();
        let autostart = self.switch(
            context,
            Target::Autostart,
            self.autostart,
            true,
            "Khởi động cùng Windows",
            Message::Autostart(!self.autostart),
        );
        let reset = self
            .pressable(
                context,
                Target::Reset,
                Look::new(p.surface, p.surface_hover, p.line, 8.0),
                true,
                Message::ResetDefaults,
            )
            .height(34.0)
            .padding(Thickness::xy(16.0, 0.0))
            .margin(Thickness::new(0.0, 24.0, 0.0, 0.0))
            .horizontal_alignment(HorizontalAlignment::Left)
            .content(label("Khôi phục mặc định", 13.0, FontWeight::NORMAL, p.muted))
            .tooltip("Khôi phục tuỳ chọn mà không xoá danh sách gõ tắt hay ứng dụng loại trừ.");

        StackPanel::new().children((
            self.section("CHÍNH TẢ"),
            StackPanel::new().children((
                self.flag_row(
                    context,
                    Some(glyph::FONT),
                    Flag::CheckSpelling,
                    "Kiểm tra chính tả",
                    "Không biến đổi các từ không phải tiếng Việt.",
                    true,
                ),
                self.flag_row(
                    context,
                    None,
                    Flag::RestoreIfWrongSpelling,
                    "Khôi phục từ sai",
                    "Gõ \"text\" sẽ giữ nguyên thay vì \"tẽt\".",
                    spelling,
                ),
                self.flag_row(
                    context,
                    None,
                    Flag::AllowConsonantZfwj,
                    "Cho phép z, f, w, j",
                    "Chấp nhận các từ mượn bắt đầu bằng z, f, w, j.",
                    spelling,
                ),
                self.flag_row(
                    context,
                    None,
                    Flag::TempOffSpelling,
                    "Tạm tắt bằng phím Ctrl",
                    "Nhấn và thả Ctrl để bỏ qua kiểm tra cho từ hiện tại.",
                    spelling,
                ),
                self.flag_row(
                    context,
                    None,
                    Flag::TempOffEngine,
                    "Tạm tắt bằng phím Alt",
                    "Nhấn và thả Alt để gõ từ hiện tại không dấu.",
                    true,
                ),
                self.flag_row(
                    context,
                    None,
                    Flag::FixRecommendBrowser,
                    "Sửa lỗi gợi ý trình duyệt",
                    "Tránh mất chữ khi thanh địa chỉ tự gợi ý.",
                    true,
                ),
            )),
            self.section("HỆ THỐNG"),
            StackPanel::new().children((
                self.row(
                    Some(glyph::POWER),
                    "Khởi động cùng Windows",
                    "Mở RustKey sẵn mỗi khi bật máy.",
                    true,
                    autostart,
                ),
                self.flag_row(
                    context,
                    Some(glyph::VOLUME),
                    Flag::HotkeyBeep,
                    "Bíp khi chuyển Việt / Anh",
                    "Phát tiếng bíp khi đổi ngôn ngữ bằng phím tắt.",
                    true,
                ),
            )),
            self.section("LOẠI TRỪ ỨNG DỤNG"),
            self.excluded_apps(context, ExclusionTarget::All),
            self.section("LOẠI TRỪ IME THEO ỨNG DỤNG"),
            self.excluded_apps(context, ExclusionTarget::Ime),
            self.section("ỨNG DỤNG LINUX (WSL)"),
            self.clipboard_options(context),
            reset,
        ))
    }

    fn excluded_apps(&self, context: &ViewContext<Self>, target: ExclusionTarget) -> View {
        let apps = self.available_apps.as_deref().unwrap_or_default();
        let (excluded, selected, description, list_name) = match target {
            ExclusionTarget::All => (
                &self.settings.excluded_apps,
                self.selected_app,
                "RustKey không xử lý phím trong các ứng dụng được loại trừ.",
                "Danh sách ứng dụng loại trừ",
            ),
            ExclusionTarget::Ime => (
                &self.settings.ime_excluded_apps,
                self.selected_ime_app,
                "Các ứng dụng này dùng keyboard hook thay vì IME của RustKey.",
                "Danh sách ứng dụng không dùng IME",
            ),
        };
        let placeholder = if self.scanning_apps {
            "Đang tìm ứng dụng…"
        } else if apps.is_empty() {
            "Không tìm thấy ứng dụng"
        } else {
            "Chọn ứng dụng"
        };
        let choices = ComboBox::new()
            .items_source(apps.iter().map(|app| app.name.as_str()))
            .placeholder_text(placeholder)
            .selected_index(selected)
            .on_selection_changed(context.callback(move |index| Message::SelectApp(target, index)))
            .is_enabled(!self.scanning_apps && !apps.is_empty())
            .horizontal_alignment(HorizontalAlignment::Stretch)
            .automation_name(list_name);
        let add = Button::new()
            .is_enabled(
                !self.scanning_apps
                    && self
                        .selected_app(target)
                        .is_some_and(|app| !excluded.contains_key(&app.path.to_lowercase())),
            )
            .on_click(context.message(Message::AddSelectedApp(target)))
            .content("Thêm");
        let actions = StackPanel::new()
            .orientation(Orientation::Horizontal)
            .spacing(8.0)
            .children((
                add,
                Button::new()
                    .is_enabled(!self.picking_exe)
                    .on_click(context.message(Message::BrowseExe(target)))
                    .content("Chọn tệp .exe…"),
                Button::new()
                    .is_enabled(!self.scanning_apps)
                    .on_click(context.message(Message::ScanApps))
                    .content("Làm mới danh sách"),
            ));
        let list = View::keyed_fragment(excluded.iter().map(|(path, name)| {
            let remove = Button::new()
                .automation_name(format!("Bỏ loại trừ {name}"))
                .on_click(context.message(Message::RemoveExcludedApp(target, path.clone())))
                .content("Bỏ loại trừ");
            (path.clone(), self.row(None, name, path, true, remove))
        }));
        StackPanel::new()
            .spacing(8.0)
            .children((
                wrapping(description),
                choices,
                actions,
                list,
            ))
    }

    /// Clipboard typing mode and the paste shortcut.
    fn clipboard_options(&self, context: &ViewContext<Self>) -> View {
        let clipboard = self.settings.clipboard;
        let mode = ComboBox::new()
            .items_source(ClipboardMode::ALL.map(ClipboardMode::name))
            .selected_index(ClipboardMode::ALL.iter().position(|m| *m == clipboard.mode))
            .on_selection_changed(context.callback(Message::ClipboardMode))
            .min_width(0.0)
            .width(170.0)
            .automation_name("Gõ bằng cách dán");
        let paste_key = ComboBox::new()
            .items_source(PasteKey::ALL.map(PasteKey::name))
            .selected_index(PasteKey::ALL.iter().position(|k| *k == clipboard.paste_key))
            .on_selection_changed(context.callback(Message::PasteKey))
            .is_enabled(clipboard.mode != ClipboardMode::Off)
            .min_width(0.0)
            .width(170.0)
            .automation_name("Phím dán");
        StackPanel::new().children((
            self.row(
                Some(glyph::PASTE),
                "Gõ bằng cách dán",
                "Giúp gõ có dấu trong ứng dụng Linux chạy qua WSL.",
                true,
                mode.into(),
            ),
            self.row(
                None,
                "Phím dán",
                "Terminal Linux thường dùng Ctrl+Shift+V.",
                clipboard.mode != ClipboardMode::Off,
                paste_key.into(),
            ),
        ))
    }

    fn error_bar(&self, context: &ViewContext<Self>) -> View {
        match &self.error {
            Some(message) => InfoBar::new()
                .title("Lỗi")
                .message(message.clone())
                .severity(InfoBarSeverity::Error)
                .is_open(true)
                .is_closable(true)
                .on_closed(context.message(Message::DismissError))
                .margin(Thickness::new(0.0, 0.0, 0.0, 16.0))
                .into(),
            None => View::empty(),
        }
    }

    /// Version and link on the left, a summary of the current mode on the right.
    fn status_bar(&self) -> View {
        let config = &self.settings.config;
        let mut status = format!(
            "{} · {}",
            if config.vietnamese { "Tiếng Việt" } else { "Tiếng Anh" },
            config.input_type.name()
        );
        if config.smart_switch {
            status.push_str(" · Thông minh");
        }
        let about = StackPanel::new()
            .orientation(Orientation::Horizontal)
            .spacing(4.0)
            .vertical_alignment(VerticalAlignment::Center)
            .children((
                caption(&format!("Phiên bản {}", env!("CARGO_PKG_VERSION")))
                    .vertical_alignment(VerticalAlignment::Center),
                caption("·").vertical_alignment(VerticalAlignment::Center),
                link("GitHub", REPOSITORY_URL),
            ));
        Border::new()
            .padding(Thickness::new(24.0, 2.0, 24.0, 2.0))
            .border_thickness(Thickness::new(0.0, 1.0, 0.0, 0.0))
            .border_brush(self.palette().line)
            .content(
                Grid::new()
                    .columns([GridLength::STAR, GridLength::Auto])
                    .children((
                        cell(0, 0, about),
                        cell(0, 1, caption(&status).vertical_alignment(VerticalAlignment::Center)),
                    )),
            )
    }
}

/// Shows the settings window (blocks until it is closed).
pub fn run() -> anyhow::Result<()> {
    let icon = write_icon();
    std::thread::spawn(|| win::prepare_window_when_shown(WINDOW_TITLE, WINDOW_SIZE.0, WINDOW_SIZE.1));
    App::run_component::<SettingsWindow>(SettingsInput { icon })?;
    Ok(())
}

/// Writes the application icon next to the settings so WinUI can load it by path.
fn write_icon() -> Option<&'static str> {
    const ICON: &[u8] = include_bytes!("../assets/icon.ico");
    let path = settings::data_dir().ok()?.join("icon.ico");
    let up_to_date = std::fs::metadata(&path).is_ok_and(|m| m.len() == ICON.len() as u64);
    if !up_to_date {
        std::fs::create_dir_all(path.parent()?).ok()?;
        std::fs::write(&path, ICON).ok()?;
    }
    let path = path.to_str()?.to_owned();
    Some(Box::leak(path.into_boxed_str()))
}

#[cfg(test)]
mod tests {
    use super::*;

    const ALL_FLAGS: [Flag; 21] = [
        Flag::FreeMark,
        Flag::CheckSpelling,
        Flag::ModernOrthography,
        Flag::QuickTelex,
        Flag::RestoreIfWrongSpelling,
        Flag::FixRecommendBrowser,
        Flag::UseMacro,
        Flag::UseMacroInEnglishMode,
        Flag::AutoCapsMacro,
        Flag::UpperCaseFirstChar,
        Flag::TempOffSpelling,
        Flag::TempOffEngine,
        Flag::AllowConsonantZfwj,
        Flag::QuickStartConsonant,
        Flag::QuickEndConsonant,
        Flag::SmartSwitch,
        Flag::HotkeyControl,
        Flag::HotkeyAlt,
        Flag::HotkeyShift,
        Flag::HotkeyMeta,
        Flag::HotkeyBeep,
    ];

    #[test]
    fn flags_toggle_independent_fields() {
        for flag in ALL_FLAGS {
            let mut config = Config::default();
            let before = flag.get(&config);
            flag.set(&mut config, !before);
            assert_eq!(flag.get(&config), !before, "{flag:?}");
            let changed = ALL_FLAGS
                .iter()
                .filter(|other| other.get(&config) != other.get(&Config::default()))
                .count();
            assert_eq!(changed, 1, "{flag:?} changed other fields");
        }
    }

    #[test]
    fn hotkey_key_names() {
        assert_eq!(hotkey_key_name(None), "không");
        assert_eq!(hotkey_key_name(Some(keys::KEY_SPACE)), "Space");
        assert_eq!(hotkey_key_name(Some(keys::KEY_Z)), "Z");
        assert_eq!(hotkey_keys().len(), 38);
    }
}
