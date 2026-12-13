//! Interface colors, radii and fonts.

use gpui::{App, Global, Hsla, Pixels, SharedString};
use serde::Deserialize;
use std::ops::Deref;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ThemeMode {
    Dark,
    Light,
}

/// Theme definitions file
#[derive(Debug, Deserialize)]
pub struct ThemeSet {
    pub themes: Vec<Theme>,
}

/// One complete theme
#[derive(Clone, Debug, Deserialize)]
pub struct Theme {
    pub name: SharedString,
    pub mode: ThemeMode,
    #[serde(rename = "font.family")]
    pub font_family: SharedString,
    #[serde(rename = "font.size")]
    pub font_size: Pixels,
    pub radius: Pixels,
    #[serde(rename = "radius.lg")]
    pub radius_lg: Pixels,
    pub colors: ThemeColors,
}

#[derive(Clone, Debug, Deserialize)]
pub struct ThemeColors {
    pub background: Hsla,
    pub foreground: Hsla,
    pub border: Hsla,
    #[serde(rename = "muted.background")]
    pub muted: Hsla,
    #[serde(rename = "muted.foreground")]
    pub muted_foreground: Hsla,
    #[serde(rename = "secondary.background")]
    pub secondary: Hsla,
    #[serde(rename = "secondary.hover.background")]
    pub secondary_hover: Hsla,
    #[serde(rename = "secondary.active.background")]
    pub secondary_active: Hsla,
    #[serde(rename = "accent.background")]
    pub accent: Hsla,
    #[serde(rename = "accent.foreground")]
    pub accent_foreground: Hsla,
    #[serde(rename = "sidebar.background")]
    pub sidebar: Hsla,
    #[serde(rename = "sidebar.border")]
    pub sidebar_border: Hsla,
    #[serde(rename = "title_bar.background")]
    pub title_bar: Hsla,
    #[serde(rename = "title_bar.border")]
    pub title_bar_border: Hsla,
    #[serde(rename = "status_bar.background")]
    pub status_bar: Hsla,
    #[serde(rename = "status_bar.border")]
    pub status_bar_border: Hsla,
    #[serde(rename = "popover.background")]
    pub popover: Hsla,
    #[serde(rename = "popover.foreground")]
    pub popover_foreground: Hsla,
    #[serde(rename = "list.background")]
    pub list: Hsla,
    #[serde(rename = "list.hover.background")]
    pub list_hover: Hsla,
    #[serde(rename = "selection.background")]
    pub selection: Hsla,
    #[serde(rename = "input.border")]
    pub input_border: Hsla,
    pub caret: Hsla,
    pub ring: Hsla,
    #[serde(rename = "info.background")]
    pub info: Hsla,
    #[serde(rename = "danger.background")]
    pub danger: Hsla,
    #[serde(rename = "primary.background")]
    pub primary: Hsla,
    #[serde(rename = "primary.foreground")]
    pub primary_foreground: Hsla,
    #[serde(rename = "primary.hover.background")]
    pub primary_hover: Hsla,
    #[serde(rename = "primary.active.background")]
    pub primary_active: Hsla,
    #[serde(rename = "slider.background")]
    pub slider_bar: Hsla,
    #[serde(rename = "slider.thumb.background")]
    pub slider_thumb: Hsla,
    #[serde(rename = "progress.bar.background")]
    pub progress_bar: Hsla,
    #[serde(rename = "window.border")]
    pub window_border: Hsla,
    #[serde(rename = "button.background")]
    pub button: Hsla,
    #[serde(rename = "button.foreground")]
    pub button_foreground: Hsla,
    #[serde(rename = "button.hover.background")]
    pub button_hover: Hsla,
    #[serde(rename = "button.active.background")]
    pub button_active: Hsla,
}

impl Deref for Theme {
    type Target = ThemeColors;

    fn deref(&self) -> &ThemeColors {
        &self.colors
    }
}

impl Global for Theme {}

impl Theme {
    pub fn is_dark(&self) -> bool {
        self.mode == ThemeMode::Dark
    }

    pub fn theme_name(&self) -> &SharedString {
        &self.name
    }

    /// Makes `theme` the active theme and redraws every window.
    pub fn activate(theme: Theme, cx: &mut App) {
        cx.set_global(theme);
        cx.refresh_windows();
    }
}

pub trait ActiveTheme {
    fn theme(&self) -> &Theme;
}

impl ActiveTheme for App {
    fn theme(&self) -> &Theme {
        self.global::<Theme>()
    }
}
