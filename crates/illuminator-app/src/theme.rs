//! Illuminator application theming.

use gpui::*;
use illuminator_core::geometry::ViewPlane;
use std::borrow::Cow;
use std::sync::{Arc, LazyLock};

/// See illuminator/crates/illuminator-app/assets/fonts/ for licenses.
const FONTS: &[&[u8]] = &[
    include_bytes!("../assets/fonts/source-sans/SourceSans3-Regular.ttf"),
    include_bytes!("../assets/fonts/source-sans/SourceSans3-Bold.ttf"),
    include_bytes!("../assets/fonts/paper/PaperMono-Regular.ttf"),
];
const INTERFACE_FONT_FEATURES: &[&str] = &["calt", "tnum", "cv03", "cv04", "cv05", "cv11"];

pub const VIEW_BACKGROUND: u32 = 0x000000;
pub const VIEW_TEXT_COLOR: u32 = 0x999999;
pub const ORIENTATION_LABEL_COLOR: u32 = 0xe8c547;
const CROSSHAIR_COLOR_SAGITTAL: u32 = 0xff3352;
const CROSSHAIR_COLOR_CORONAL: u32 = 0x8bdc00;
const CROSSHAIR_COLOR_AXIAL: u32 = 0x2890ff;
const CROSSHAIR_ALPHA: u32 = 0xb3; // 70% opacity
pub const PLOT_CURVE_COLORS: [u32; 8] = [
    0x5aa9ff, 0xf5a65b, 0x6fcf97, 0xf2757a, 0xc39bff, 0xf2d15b, 0x56d4e0, 0xf78fc4,
];

pub struct Theme {
    pub font_family: &'static str,
    pub font_size: Pixels,
    pub radius: Pixels,
    pub radius_lg: Pixels,
    // surfaces
    pub background: Hsla,
    pub muted: Hsla,
    pub secondary: Hsla,
    pub sidebar: Hsla,
    pub list: Hsla,
    pub title_bar: Hsla,
    pub status_bar: Hsla,
    pub popover: Hsla,
    // text
    pub foreground: Hsla,
    pub muted_foreground: Hsla,
    pub popover_foreground: Hsla,
    pub caret: Hsla,
    // lines
    pub border: Hsla,
    pub input_border: Hsla,
    pub sidebar_border: Hsla,
    pub title_bar_border: Hsla,
    pub status_bar_border: Hsla,
    pub window_border: Hsla,
    pub ring: Hsla,
    // controls
    pub button: Hsla,
    pub button_foreground: Hsla,
    pub button_hover: Hsla,
    pub button_active: Hsla,
    pub secondary_hover: Hsla,
    pub secondary_active: Hsla,
    pub list_hover: Hsla,
    pub slider_bar: Hsla,
    pub slider_thumb: Hsla,
    pub progress_bar: Hsla,
    // states
    pub primary: Hsla,
    pub primary_foreground: Hsla,
    pub accent: Hsla,
    pub accent_foreground: Hsla,
    pub selection: Hsla,
    pub info: Hsla,
    pub danger: Hsla,
}

static THEME: LazyLock<Theme> = LazyLock::new(|| {
    let color = |hex: u32| Hsla::from(rgb(hex));
    let tint = |hex: u32| Hsla::from(rgba(hex));

    Theme {
        font_family: "Source Sans 3",
        font_size: px(14.0),
        radius: px(2.0),
        radius_lg: px(3.0),

        background: color(0x363636),
        muted: color(0x3e3e3e),
        secondary: color(0x181818),
        sidebar: color(0x363636),
        list: color(0x242424),
        title_bar: color(0x2a2a2a),
        status_bar: color(0x2a2a2a),
        popover: color(0x464646),

        foreground: color(0xb5b5b5),
        muted_foreground: color(0x868686),
        popover_foreground: color(0xb5b5b5),
        caret: color(0xb5b5b5),

        border: color(0x111111),
        input_border: color(0x111111),
        sidebar_border: color(0x2a2a2a),
        title_bar_border: color(0x2a2a2a),
        status_bar_border: color(0x2a2a2a),
        window_border: color(0x111111),
        ring: color(0x919191),

        button: color(0x464646),
        button_foreground: color(0xb5b5b5),
        button_hover: color(0x5d5d5d),
        button_active: color(0x696969),
        secondary_hover: tint(0xffffff14),
        secondary_active: tint(0xffffff26),
        list_hover: tint(0xffffff14),
        slider_bar: color(0x03c3d5),
        slider_thumb: color(0xb5b5b5),
        progress_bar: color(0xffad56),

        primary: color(0xffad56),
        primary_foreground: color(0x070707),
        accent: color(0xb0ddeb),
        accent_foreground: color(0x070707),
        selection: color(0x637e86), // readable under light text
        info: color(0x03c3d5),
        danger: color(0xe76942),
    }
});

pub trait ActiveTheme {
    fn theme(&self) -> &'static Theme;
}

impl ActiveTheme for App {
    fn theme(&self) -> &'static Theme {
        &THEME
    }
}

// loads the fonts
pub fn initialize(cx: &mut App) {
    let fonts = FONTS.iter().map(|font| Cow::Borrowed(*font)).collect();
    if let Err(error) = cx.text_system().add_fonts(fonts) {
        eprintln!("Illuminator: could not load fonts. {error}");
    }
    cx.set_reduce_motion(true);
}

pub fn interface_font(cx: &App) -> Font {
    Font {
        features: interface_font_features(),
        ..font(cx.theme().font_family)
    }
}

fn interface_font_features() -> FontFeatures {
    let features = INTERFACE_FONT_FEATURES
        .iter()
        .map(|tag| (tag.to_string(), 1));
    FontFeatures(Arc::new(features.collect()))
}

/// Font size and colors for a window's root element
pub fn window_root(root: Div, cx: &App) -> Div {
    let theme = cx.theme();
    root.size_full()
        .font(interface_font(cx))
        .text_size(theme.font_size)
        .bg(theme.background)
        .text_color(theme.foreground)
}

/// The histogram curve color of the layer at index
pub fn curve_color(index: usize) -> Hsla {
    rgb(PLOT_CURVE_COLORS[index % PLOT_CURVE_COLORS.len()]).into()
}

pub fn plane_color(plane: ViewPlane) -> u32 {
    match plane {
        ViewPlane::Sagittal => CROSSHAIR_COLOR_SAGITTAL,
        ViewPlane::Coronal => CROSSHAIR_COLOR_CORONAL,
        ViewPlane::Axial => CROSSHAIR_COLOR_AXIAL,
    }
}

pub fn crosshair_colors(axis: ViewPlane) -> [u32; 2] {
    let planes = match axis {
        ViewPlane::Axial => [ViewPlane::Sagittal, ViewPlane::Coronal],
        ViewPlane::Coronal => [ViewPlane::Sagittal, ViewPlane::Axial],
        ViewPlane::Sagittal => [ViewPlane::Coronal, ViewPlane::Axial],
    };
    planes.map(|plane| plane_color(plane) << 8 | CROSSHAIR_ALPHA)
}
