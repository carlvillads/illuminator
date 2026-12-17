//! The app icons.
//!
//! Icons from IBM's Carbon Design System, licensed under Apache 2.0:
//! <https://carbondesignsystem.com>

use gpui::*;
use std::borrow::Cow;

use crate::controls::IconPath;

macro_rules! application_ui_icons {
    ($($name:ident => $file:literal,)*) => {
        #[derive(Debug, Clone, Copy, PartialEq, Eq)]
        #[allow(dead_code)]
        pub enum ApplicationUiIcon {
            $($name,)*
        }

        impl ApplicationUiIcon {
            #[cfg(test)]
            const ALL: &[Self] = &[$(Self::$name,)*];
        }

        impl IconPath for ApplicationUiIcon {
            fn path(self) -> SharedString {
                match self {
                    $(Self::$name => concat!("carbon/", $file),)*
                }
                .into()
            }
        }

        const ICON_FILES: &[(&str, &[u8])] = &[
            $((
                concat!("carbon/", $file),
                include_bytes!(concat!("../assets/icons/", $file)),
            ),)*
        ];
    };
}

application_ui_icons! {
    Close => "close.svg",
    Compare => "hanging-protocol.svg",
    CornerText => "dicom--overlay.svg",
    Crosshair => "3D-cursor--alt.svg",
    FolderOpen => "folder--open.svg",
    Grid => "grid.svg",
    Lightbox => "thumbnail--2.svg",
    Help => "help.svg",
    CursorSynchronization => "sync-settings.svg",
    Orthogonal => "3D-MPR-Toggle.svg",
    Pause => "pause.svg",
    Play => "play.svg",
    Radiological => "reflect--horizontal.svg",
    SingleView => "array-users.svg",
    View => "view.svg",
    ViewOff => "view--off.svg",
    Reload => "renew--alt.svg",
    Mip => "shape--exclude.svg",
    Camera => "camera.svg",
    Expand => "maximize.svg",
    Checkmark => "checkmark.svg",
    CaretDown => "caret--down.svg",
    CaretLeft => "caret--left.svg",
    Settings => "settings.svg",
    SyncronizeAll => "registration.svg",
    VoxelAxes => "chart--3D.svg",
    SidebarOpen => "open-panel--filled--right.svg",
    SidebarClosed => "open-panel--right.svg",
}

const WINDOW_BUTTON_ICON_FILES: &[(&str, &[u8])] = &[
    (
        "window/subtract--large.svg",
        include_bytes!("../assets/icons/window/subtract--large.svg"),
    ),
    (
        "window/square--outline.svg",
        include_bytes!("../assets/icons/window/square--outline.svg"),
    ),
    (
        "window/replicate.svg",
        include_bytes!("../assets/icons/window/replicate.svg"),
    ),
    (
        "window/close--large.svg",
        include_bytes!("../assets/icons/window/close--large.svg"),
    ),
];

fn bundled_files() -> impl Iterator<Item = &'static (&'static str, &'static [u8])> {
    ICON_FILES.iter().chain(WINDOW_BUTTON_ICON_FILES)
}

pub struct ApplicationAssets;

impl AssetSource for ApplicationAssets {
    fn load(&self, path: &str) -> Result<Option<Cow<'static, [u8]>>> {
        let bundled = bundled_files().find(|(name, _)| *name == path);
        Ok(bundled.map(|(_, bytes)| Cow::Borrowed(*bytes)))
    }

    fn list(&self, path: &str) -> Result<Vec<SharedString>> {
        Ok(bundled_files()
            .map(|(name, _)| *name)
            .filter(|name| name.starts_with(path))
            .map(SharedString::from)
            .collect())
    }
}

#[cfg(test)]
mod tests {
    use super::{ApplicationAssets, ApplicationUiIcon};
    use crate::controls::window_frame::WINDOW_BUTTON_ICONS;
    use crate::controls::{CARET_DOWN_ICON, CHECKMARK_ICON, IconPath};
    use gpui::AssetSource;

    #[test]
    fn every_icon_is_an_svg() {
        let paths = ApplicationUiIcon::ALL
            .iter()
            .map(|icon| icon.path().to_string());
        for path in paths {
            let bytes = ApplicationAssets.load(&path).unwrap().unwrap();
            assert!(bytes.starts_with(b"<svg"), "{path}");
        }
    }

    #[test]
    fn controls_find_their_icons() {
        for path in [CHECKMARK_ICON, CARET_DOWN_ICON]
            .iter()
            .chain(WINDOW_BUTTON_ICONS)
        {
            assert!(ApplicationAssets.load(path).unwrap().is_some(), "{path}");
        }
    }
}
