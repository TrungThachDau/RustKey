//! Persistent settings shared by the tray process and the settings window.
//!
//! Everything lives in `%APPDATA%\RustKey`:
//! * `settings.json` - [`Settings`] (engine options and per-application memory),
//! * `macros.txt` - the macro table in UniKey's text format.

use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::time::SystemTime;

use anyhow::{Context, Result};
use rustkey_engine::{Config, MacroTable};
use serde::{Deserialize, Serialize};

const APP_DIR: &str = "RustKey";
const SETTINGS_FILE: &str = "settings.json";
const MACROS_FILE: &str = "macros.txt";

/// What RustKey remembers about an application when smart switch is enabled.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct AppMemory {
    /// Language last used in the application.
    pub vietnamese: bool,
}

/// When typed text is delivered through the clipboard instead of Unicode
/// key events.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ClipboardMode {
    /// Never.
    Off,
    /// Only in remote applications (WSLg, RemoteApp) that drop Unicode keys.
    #[default]
    Auto,
    /// In every application.
    Always,
}

impl ClipboardMode {
    pub const ALL: [Self; 3] = [Self::Off, Self::Auto, Self::Always];

    pub fn name(self) -> &'static str {
        match self {
            Self::Off => "Tắt",
            Self::Auto => "Tự động (WSLg)",
            Self::Always => "Luôn dùng",
        }
    }
}

/// Shortcut sent to make the application paste.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PasteKey {
    #[default]
    CtrlV,
    /// For Linux terminals, where Ctrl+V inserts a literal character.
    CtrlShiftV,
    ShiftInsert,
}

impl PasteKey {
    pub const ALL: [Self; 3] = [Self::CtrlV, Self::CtrlShiftV, Self::ShiftInsert];

    pub fn name(self) -> &'static str {
        match self {
            Self::CtrlV => "Ctrl+V",
            Self::CtrlShiftV => "Ctrl+Shift+V",
            Self::ShiftInsert => "Shift+Insert",
        }
    }
}

/// Clipboard typing options.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct ClipboardSettings {
    pub mode: ClipboardMode,
    pub paste_key: PasteKey,
}

impl ClipboardSettings {
    /// Whether text typed into the foreground application goes through the
    /// clipboard; `remote` tells if that application is a remote window.
    pub fn applies(self, remote: bool) -> bool {
        match self.mode {
            ClipboardMode::Off => false,
            ClipboardMode::Auto => remote,
            ClipboardMode::Always => true,
        }
    }
}

/// Which component types the text.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TypingMode {
    /// The keyboard hook of the tray process, in every application.
    Hook,
    /// The text service (IME) in applications where it is the active
    /// keyboard; the hook everywhere else.
    #[default]
    Ime,
}

/// All persisted settings.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    /// Engine options.
    pub config: Config,
    /// Clipboard typing options.
    pub clipboard: ClipboardSettings,
    /// Hook or text service.
    pub typing_mode: TypingMode,
    /// Per application memory keyed by the lower case executable name.
    pub apps: BTreeMap<String, AppMemory>,
    /// Exclusions keyed by the full executable path in lower case.
    pub excluded_apps: BTreeMap<String, String>,
    /// Apps that must use the keyboard hook instead of the text service.
    pub ime_excluded_apps: BTreeMap<String, String>,
}

/// `%APPDATA%\RustKey`.
pub fn data_dir() -> Result<PathBuf> {
    let base = std::env::var_os("APPDATA").context("APPDATA is not set")?;
    Ok(PathBuf::from(base).join(APP_DIR))
}

fn settings_path() -> Result<PathBuf> {
    Ok(data_dir()?.join(SETTINGS_FILE))
}

/// Last modification time of `settings.json`, used to notice changes made by
/// the other process.
pub fn settings_modified() -> Option<SystemTime> {
    fs::metadata(settings_path().ok()?).ok()?.modified().ok()
}

fn macros_path() -> Result<PathBuf> {
    Ok(data_dir()?.join(MACROS_FILE))
}

/// Writes `contents` atomically (temporary file + rename).
fn write_atomic(path: &Path, contents: &str) -> Result<()> {
    if let Some(dir) = path.parent() {
        fs::create_dir_all(dir).with_context(|| format!("creating {}", dir.display()))?;
    }
    let tmp = path.with_extension("tmp");
    fs::write(&tmp, contents).with_context(|| format!("writing {}", tmp.display()))?;
    fs::rename(&tmp, path).with_context(|| format!("replacing {}", path.display()))?;
    Ok(())
}

impl Settings {
    pub fn excludes_app(&self, executable: &str) -> bool {
        self.excluded_apps.contains_key(&executable.to_lowercase())
    }

    pub fn excludes_ime(&self, executable: &str) -> bool {
        self.ime_excluded_apps
            .contains_key(&executable.to_lowercase())
    }

    /// Loads the settings, falling back to defaults when the file is missing
    /// or unreadable.
    pub fn load() -> Self {
        Self::try_load().unwrap_or_default()
    }

    fn try_load() -> Result<Self> {
        let path = settings_path()?;
        let text = fs::read_to_string(&path).with_context(|| format!("reading {}", path.display()))?;
        serde_json::from_str(&text).with_context(|| format!("parsing {}", path.display()))
    }

    /// Saves the settings.
    pub fn save(&self) -> Result<()> {
        let text = serde_json::to_string_pretty(self)?;
        write_atomic(&settings_path()?, &text)
    }
}

/// Loads the macro table.
pub fn load_macros() -> MacroTable {
    let mut table = MacroTable::new();
    if let Ok(path) = macros_path()
        && let Ok(text) = fs::read_to_string(path)
    {
        table.load_from_str(&text);
    }
    table
}

/// Saves the macro table.
pub fn save_macros(table: &MacroTable) -> Result<()> {
    write_atomic(&macros_path()?, &table.to_file_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn settings_round_trip_through_json() -> Result<()> {
        let mut settings = Settings::default();
        settings.config.quick_telex = true;
        settings.apps.insert(
            "code.exe".into(),
            AppMemory { vietnamese: false },
        );
        settings
            .excluded_apps
            .insert(r"c:\tools\code.exe".into(), "Code".into());
        let text = serde_json::to_string(&settings)?;
        let parsed: Settings = serde_json::from_str(&text)?;
        assert_eq!(parsed, settings);
        Ok(())
    }

    #[test]
    fn missing_fields_use_defaults() -> Result<()> {
        let parsed: Settings = serde_json::from_str(r#"{"config":{"quick_telex":true}}"#)?;
        assert!(parsed.config.quick_telex);
        assert!(parsed.config.check_spelling);
        assert!(parsed.apps.is_empty());
        assert!(parsed.excluded_apps.is_empty());
        assert!(parsed.ime_excluded_apps.is_empty());
        assert_eq!(parsed.clipboard, ClipboardSettings::default());
        Ok(())
    }

    #[test]
    fn exclusion_matches_full_path_regardless_of_case() -> Result<()> {
        let settings: Settings = serde_json::from_str(
            r#"{
                "excluded_apps":{"c:\\tools\\editor.exe":"Editor"},
                "ime_excluded_apps":{"c:\\tools\\terminal.exe":"Terminal"}
            }"#,
        )?;
        assert!(settings.excludes_app(r"C:\Tools\Editor.EXE"));
        assert!(!settings.excludes_app(r"D:\Tools\Editor.EXE"));
        assert!(settings.excludes_ime(r"C:\Tools\Terminal.EXE"));
        assert!(!settings.excludes_ime(r"D:\Tools\Terminal.EXE"));
        Ok(())
    }

    #[test]
    fn clipboard_settings_parse_from_snake_case() -> Result<()> {
        let parsed: Settings =
            serde_json::from_str(r#"{"clipboard":{"mode":"always","paste_key":"ctrl_shift_v"}}"#)?;
        assert_eq!(
            parsed.clipboard,
            ClipboardSettings {
                mode: ClipboardMode::Always,
                paste_key: PasteKey::CtrlShiftV,
            }
        );
        Ok(())
    }

    #[test]
    fn typing_mode_defaults_to_ime_and_parses_hook() -> Result<()> {
        let default: Settings = serde_json::from_str("{}")?;
        assert_eq!(default.typing_mode, TypingMode::Ime);
        let hook: Settings = serde_json::from_str(r#"{"typing_mode":"hook"}"#)?;
        assert_eq!(hook.typing_mode, TypingMode::Hook);
        Ok(())
    }

    #[test]
    fn auto_clipboard_mode_applies_only_to_remote_windows() {
        let auto = ClipboardSettings::default();
        assert!(auto.applies(true));
        assert!(!auto.applies(false));
    }
}
