//! User settings

use gpui::{App, Global};
use illuminator_core::colormap::Colormap;
use serde::{Deserialize, Serialize};
use std::fs;
use std::path::{Path, PathBuf};

#[derive(Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    pub window_presets: Vec<DisplayWindowPreset>,
    pub recent_files: Vec<PathBuf>,
    pub nearest_neighbor: bool,
    pub default_opacity: f32,
    pub default_colormap: String,
}

impl Settings {
    /// Colormap of new layers
    pub fn default_colormap(&self) -> Colormap {
        Colormap::from_id(&self.default_colormap).unwrap_or_default()
    }
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            window_presets: default_window_presets(),
            recent_files: Vec::new(),
            nearest_neighbor: false,
            default_opacity: 0.5,
            default_colormap: Colormap::default().id().into(),
        }
    }
}

impl Global for Settings {}

#[derive(Clone, Serialize, Deserialize)]
pub struct DisplayWindowPreset {
    pub name: String,
    pub low: f64,
    pub high: f64,
}

/// The presets of a new settings file
pub fn default_window_presets() -> Vec<DisplayWindowPreset> {
    [
        ("CT Brain  W 80 L 40", 0.0, 80.0),
        ("CT Subdural  W 200 L 75", -25.0, 175.0),
        ("CT Stroke  W 40 L 40", 20.0, 60.0),
        ("CT Soft tissue  W 400 L 50", -150.0, 250.0),
        ("CT Lung  W 1500 L -600", -1350.0, 150.0),
        ("CT Bone  W 1800 L 400", -500.0, 1300.0),
        ("PET SUV 0 to 5", 0.0, 5.0),
        ("PET SUV 0 to 10", 0.0, 10.0),
    ]
    .into_iter()
    .map(|(name, low, high)| DisplayWindowPreset {
        name: name.into(),
        low,
        high,
    })
    .collect()
}

/// Puts the default presets back
pub fn restore_default_presets(presets: &mut Vec<DisplayWindowPreset>) {
    let defaults = default_window_presets();
    presets.retain(|preset| defaults.iter().all(|default| default.name != preset.name));
    presets.splice(0..0, defaults);
}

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
    use super::{Colormap, Settings, default_window_presets, push_recent, restore_default_presets};
    use std::path::PathBuf;

    #[test]
    fn an_empty_file_loads_as_defaults() {
        let settings: Settings = toml::from_str("").unwrap();
        assert_eq!(
            settings.window_presets.len(),
            default_window_presets().len()
        );
    }

    #[test]
    fn a_hand_written_file_loads() {
        let text = "[[window_presets]]\nname = \"Liver\"\nlow = -10\nhigh = 140\n";
        let settings: Settings = toml::from_str(text).unwrap();
        assert_eq!(settings.window_presets[0].high, 140.0);
    }

    #[test]
    fn new_layer_defaults_are_readable_and_checked() {
        let mut settings = Settings {
            default_opacity: 0.35,
            ..Settings::default()
        };
        settings.default_colormap = "viridis".into();
        let text = toml::to_string_pretty(&settings).unwrap();
        assert!(text.contains("default_opacity = 0.35\n"), "{text}");
        assert!(text.contains("default_colormap = \"viridis\"\n"), "{text}");
        assert_eq!(settings.default_colormap(), Colormap::Viridis);
        settings.default_colormap = "virdis".into();
        assert_eq!(settings.default_colormap(), Colormap::Grayscale);
    }

    #[test]
    fn removed_presets_stay_removed() {
        let settings: Settings = toml::from_str("window_presets = []").unwrap();
        assert!(settings.window_presets.is_empty());
    }

    #[test]
    fn restoring_keeps_own_presets_after_the_defaults() {
        let defaults = default_window_presets();
        let mut edited = defaults[1].clone();
        edited.high += 1.0;
        let mut presets = vec![
            super::DisplayWindowPreset {
                name: "Liver".into(),
                low: -10.0,
                high: 140.0,
            },
            edited,
        ];
        restore_default_presets(&mut presets);
        assert_eq!(presets.len(), defaults.len() + 1);
        assert_eq!(presets[1].high, defaults[1].high);
        assert_eq!(presets.last().unwrap().name, "Liver");
    }

    #[test]
    fn default_presets_go_from_low_to_high() {
        for preset in default_window_presets() {
            assert!(preset.low < preset.high, "{}", preset.name);
        }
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
