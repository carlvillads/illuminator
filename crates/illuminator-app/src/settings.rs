//! User settings

use gpui::{App, Global};
use serde::{Deserialize, Serialize};
use std::fs;
use std::path::PathBuf;

#[derive(Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    pub window_presets: Vec<CustomWindowPreset>,
}

#[derive(Clone, Serialize, Deserialize)]
pub struct CustomWindowPreset {
    pub name: String,
    pub low: f64,
    pub high: f64,
}

impl Global for Settings {}

/// Loads the settings file
pub fn initialize(cx: &mut App) {
    cx.set_global(load());
}

pub fn save(settings: &Settings) -> std::io::Result<()> {
    let path = path().ok_or_else(|| std::io::Error::other("no config folder"))?;
    if let Some(folder) = path.parent() {
        fs::create_dir_all(folder)?;
    }
    fs::write(path, serde_json::to_string_pretty(settings)?)
}

fn load() -> Settings {
    let Some(path) = path() else {
        return Settings::default();
    };
    let Ok(text) = fs::read_to_string(&path) else {
        return Settings::default(); // first run of illuminator
    };
    serde_json::from_str(&text).unwrap_or_else(|error| {
        let backup = path.with_extension("json.broken");
        eprintln!("Illuminator could not read {}: {error}", path.display());
        let _ = fs::rename(&path, backup);
        Settings::default()
    })
}

fn path() -> Option<PathBuf> {
    let home = || std::env::var_os("HOME").map(PathBuf::from);
    let config = if cfg!(target_os = "macos") {
        home()?.join("Library/Application Support")
    } else if cfg!(windows) {
        PathBuf::from(std::env::var_os("APPDATA")?)
    } else {
        match std::env::var_os("XDG_CONFIG_HOME") {
            Some(directory) if !directory.is_empty() => PathBuf::from(directory),
            _ => home()?.join(".config"),
        }
    };
    Some(config.join("illuminator").join("settings.json"))
}

#[cfg(test)]
mod tests {
    use super::Settings;

    #[test]
    fn an_empty_file_loads_as_defaults() {
        let settings: Settings = serde_json::from_str("{}").unwrap();
        assert!(settings.window_presets.is_empty());
    }

    #[test]
    fn a_hand_written_file_loads() {
        let text = r#"{ "window_presets": [{ "name": "Liver", "low": -10, "high": 140 }] }"#;
        let settings: Settings = serde_json::from_str(text).unwrap();
        assert_eq!(settings.window_presets[0].high, 140.0);
    }
}
