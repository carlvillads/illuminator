//! Menu bar items.
//!
//! Only relevant for macOS builds.

use gpui::{App, KeyBinding, Menu, MenuItem, OsAction, SystemMenuType, actions};

use crate::controls::{CopySelection, CutSelection, PasteClipboard, SelectAll};
use crate::shortcuts::*;

actions!(
    illuminator,
    [
        /// Shows version and project page
        About,
        /// Hides app
        Hide,
        /// Hides all other apps
        HideOthers,
        /// Shows all apps
        ShowAll,
        /// Opens the project repository in a webbrowser
        OpenProjectPage
    ]
);

// NOTE: Reads shortcuts from key bindings, so remember to load it AFTER binding the keys!
pub fn initialize(cx: &mut App) {
    if !cfg!(target_os = "macos") {
        return; // only macos!
    }

    cx.bind_keys([
        KeyBinding::new("cmd-h", Hide, None),
        KeyBinding::new("alt-cmd-h", HideOthers, None),
    ]);

    cx.on_action(|_: &About, _| show_about());
    cx.on_action(|_: &Hide, cx| cx.hide());
    cx.on_action(|_: &HideOthers, cx| cx.hide_other_apps());
    cx.on_action(|_: &ShowAll, cx| cx.unhide_other_apps());
    cx.on_action(|_: &OpenProjectPage, cx| cx.open_url(env!("CARGO_PKG_REPOSITORY")));

    // \u{2026} is ellipses...
    cx.set_menus([
        Menu::new("Illuminator").items([
            MenuItem::action("About Illuminator", About),
            MenuItem::separator(),
            MenuItem::action("Settings\u{2026}", OpenSettings),
            MenuItem::separator(),
            MenuItem::os_submenu("Services", SystemMenuType::Services),
            MenuItem::separator(),
            MenuItem::action("Hide Illuminator", Hide),
            MenuItem::action("Hide Others", HideOthers),
            MenuItem::action("Show All", ShowAll),
            MenuItem::separator(),
            MenuItem::action("Quit Illuminator", Quit),
        ]),
        Menu::new("File").items([
            MenuItem::action("Open\u{2026}", OpenFiles),
            MenuItem::separator(),
            MenuItem::action("Reload Layer", ReloadLayer),
            MenuItem::action("Close Layer", CloseLayer),
            MenuItem::separator(),
            MenuItem::action("Copy Views as Image", CopyScreenshot),
            MenuItem::action("Save Views as Image\u{2026}", SaveScreenshot),
            MenuItem::separator(),
            MenuItem::action("Close Window", CloseWindow),
        ]),
        Menu::new("Edit").items([
            MenuItem::os_action("Cut", CutSelection, OsAction::Cut),
            MenuItem::os_action("Copy", CopySelection, OsAction::Copy),
            MenuItem::os_action("Paste", PasteClipboard, OsAction::Paste),
            MenuItem::os_action("Select All", SelectAll, OsAction::SelectAll),
        ]),
        Menu::new("View").items([
            MenuItem::action("Orthogonal", LayoutOrthogonal),
            MenuItem::action("Compare", LayoutCompare),
            MenuItem::action("Grid", LayoutGrid),
            MenuItem::action("Single View", LayoutSingle),
            MenuItem::action("Lightbox", LayoutLightbox),
            MenuItem::separator(),
            MenuItem::action("Overlay or Side by Side", ToggleOverlay),
            MenuItem::action("Crosshair", ToggleCrosshair),
            MenuItem::action("Radiological Orientation", ToggleRadiological),
            MenuItem::action("Corner Text", CycleCornerText),
            MenuItem::action("Maximum Intensity Projection", ToggleMip),
            MenuItem::separator(),
            MenuItem::action("Zoom In", ZoomIn),
            MenuItem::action("Zoom Out", ZoomOut),
            MenuItem::action("Reset Zoom", ResetZoom),
            MenuItem::separator(),
            MenuItem::action("Histogram", ShowHistogramWindow),
            MenuItem::action("Time Series", ShowTimeSeriesWindow),
        ]),
        Menu::new("Help").items([
            MenuItem::action("Keyboard Shortcuts", ShowHelp),
            MenuItem::action("Illuminator on GitHub", OpenProjectPage),
        ]),
    ]);
}

/// AppKit standard about panel
fn show_about() {
    #[cfg(target_os = "macos")]
    if let Some(main_thread) = objc2::MainThreadMarker::new() {
        objc2_app_kit::NSApplication::sharedApplication(main_thread)
            .orderFrontStandardAboutPanel(None);
    }
}
