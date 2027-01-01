//! Access to the files shared with the tray process (`%APPDATA%\RustKey`).

use std::collections::BTreeMap;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::time::SystemTime;

use rustkey_engine::{Config, MacroTable};
use serde::Deserialize;

const APP_DIR: &str = "RustKey";
const SETTINGS_FILE: &str = "settings.json";
const MACROS_FILE: &str = "macros.txt";

/// Which component types the text; mirrors `TypingMode` of `rustkey.exe`.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
enum TypingMode {
    /// The keyboard hook of `rustkey.exe`; the text service stays out of the way.
    Hook,
    #[default]
    Ime,
}

/// The part of `settings.json` the text service cares about.
#[derive(Debug, Default, Deserialize)]
#[serde(default)]
pub struct SettingsFile {
    pub config: Config,
    typing_mode: TypingMode,
    excluded_apps: BTreeMap<String, String>,
    ime_excluded_apps: BTreeMap<String, String>,
}

impl SettingsFile {
    /// Whether TSF should process keys in this executable.
    pub fn ime_enabled_for(&self, executable: Option<&str>) -> bool {
        self.typing_mode == TypingMode::Ime
            && !executable.is_some_and(|path| {
                let path = path.to_lowercase();
                self.excluded_apps.contains_key(&path) || self.ime_excluded_apps.contains_key(&path)
            })
    }
}

/// Configuration, or defaults when the file is missing or invalid.
pub fn load_settings() -> SettingsFile {
    settings_path()
        .and_then(|path| fs::read_to_string(path).ok())
        .and_then(|text| serde_json::from_str(&text).ok())
        .unwrap_or_default()
}

fn data_dir() -> Option<PathBuf> {
    Some(PathBuf::from(std::env::var_os("APPDATA")?).join(APP_DIR))
}

fn settings_path() -> Option<PathBuf> {
    Some(data_dir()?.join(SETTINGS_FILE))
}

/// Macro table.
pub fn load_macros() -> MacroTable {
    let mut table = MacroTable::new();
    if let Some(path) = data_dir().map(|dir| dir.join(MACROS_FILE))
        && let Ok(text) = fs::read_to_string(path)
    {
        table.load_from_str(&text);
    }
    table
}

/// Last modification time of `settings.json`.
pub fn settings_modified() -> Option<SystemTime> {
    fs::metadata(settings_path()?).ok()?.modified().ok()
}

fn write_atomic(path: &Path, contents: &str) -> io::Result<()> {
    let tmp = path.with_extension("tmp");
    fs::write(&tmp, contents)?;
    fs::rename(&tmp, path)
}

/// Stores the language in `settings.json`, leaving every other field alone.
pub fn save_language(vietnamese: bool) -> io::Result<()> {
    let path = settings_path().ok_or_else(|| io::Error::other("APPDATA is not set"))?;
    let mut root: serde_json::Value = fs::read_to_string(&path)
        .ok()
        .and_then(|text| serde_json::from_str(&text).ok())
        .unwrap_or_else(|| serde_json::json!({}));
    let Some(object) = root.as_object_mut() else {
        return Err(io::Error::other("settings.json is not an object"));
    };
    let config = object
        .entry("config")
        .or_insert_with(|| serde_json::json!({}));
    let Some(config) = config.as_object_mut() else {
        return Err(io::Error::other("settings.json has an invalid config"));
    };
    config.insert("vietnamese".into(), vietnamese.into());
    if let Some(dir) = path.parent() {
        fs::create_dir_all(dir)?;
    }
    write_atomic(&path, &serde_json::to_string_pretty(&root)?)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn settings_file_ignores_unrelated_fields() {
        let parsed: Result<SettingsFile, _> =
            serde_json::from_str(r#"{"config":{"vietnamese":false},"apps":{"a.exe":{}}}"#);
        assert!(parsed.is_ok_and(|file| !file.config.vietnamese));
    }

    #[test]
    fn typing_mode_defaults_to_ime_and_parses_hook() {
        let default: Result<SettingsFile, _> = serde_json::from_str("{}");
        assert!(default.is_ok_and(|file| file.typing_mode == TypingMode::Ime));
        let hook: Result<SettingsFile, _> = serde_json::from_str(r#"{"typing_mode":"hook"}"#);
        assert!(hook.is_ok_and(|file| file.typing_mode == TypingMode::Hook));
    }

    #[test]
    fn ime_excludes_only_the_configured_executable_path() -> serde_json::Result<()> {
        let file: SettingsFile = serde_json::from_str(
            r#"{
                "excluded_apps":{"c:\\tools\\editor.exe":"Editor"},
                "ime_excluded_apps":{"c:\\tools\\terminal.exe":"Terminal"}
            }"#,
        )?;
        assert!(!file.ime_enabled_for(Some(r"c:\tools\editor.exe")));
        assert!(!file.ime_enabled_for(Some(r"C:\Tools\Terminal.EXE")));
        assert!(file.ime_enabled_for(Some(r"d:\tools\editor.exe")));
        Ok(())
    }
}
