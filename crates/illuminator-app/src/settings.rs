//! User settings

use gpui::{App, Global};
use serde::{Deserialize, Serialize};
use std::fs;
use std::path::{Path, PathBuf};

#[derive(Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    pub window_presets: Vec<CustomWindowPreset>,
    pub recent_files: Vec<PathBuf>,
    pub nearest_neighbor: bool,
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
    fs::write(
        path,
        toml::to_string_pretty(settings).map_err(std::io::Error::other)?,
    )
}

/// Puts `path` first among the recent files, and tells the OS and menu bar
pub fn add_recent_file(path: &Path, cx: &mut App) {
    // in case of relative paths when launched from terminal
    let Ok(path) = std::path::absolute(path) else {
        return;
    };

    push_recent(&mut cx.global_mut::<Settings>().recent_files, path.clone());
    save_or_report(cx);
    crate::native::add_recent_file(&path, cx);
    crate::menus::refresh(cx);
}

pub fn clear_recent_files(cx: &mut App) {
    cx.global_mut::<Settings>().recent_files.clear();
    save_or_report(cx);
    crate::menus::refresh(cx);
}

/// Moves `path` to the front without duplicates keeping at most 10
fn push_recent(recent: &mut Vec<PathBuf>, path: PathBuf) {
    recent.retain(|recent| *recent != path);
    recent.insert(0, path);
    recent.truncate(10);
}

fn save_or_report(cx: &App) {
    if let Err(error) = save(cx.global::<Settings>()) {
        eprintln!("Illuminator could not save settings: {error}");
    }
}

fn load() -> Settings {
    let Some(path) = path() else {
        return Settings::default();
    };
    let Ok(text) = fs::read_to_string(&path) else {
        return Settings::default(); // first run of illuminator
    };
    toml::from_str(&text).unwrap_or_else(|error| {
        let backup = path.with_extension("toml.broken");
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
    Some(config.join("illuminator").join("settings.toml"))
}

#[cfg(test)]
mod tests {
    use super::{Settings, push_recent};
    use std::path::PathBuf;

    #[test]
    fn an_empty_file_loads_as_defaults() {
        let settings: Settings = toml::from_str("").unwrap();
        assert!(settings.window_presets.is_empty());
    }

    #[test]
    fn a_hand_written_file_loads() {
        let text = "[[window_presets]]\nname = \"Liver\"\nlow = -10\nhigh = 140\n";
        let settings: Settings = toml::from_str(text).unwrap();
        assert_eq!(settings.window_presets[0].high, 140.0);
    }

    #[test]
    fn a_reopened_file_moves_to_the_front_once() {
        let mut recent = Vec::new();
        for name in ["a", "b", "a"] {
            push_recent(&mut recent, PathBuf::from(name));
        }
        assert_eq!(recent, [PathBuf::from("a"), PathBuf::from("b")]);
    }
}
