//! OS specific features.

use gpui::{App, Window};
use std::cell::Cell;
use std::path::Path;

/// macOS: Make the windows made by AppKit dark to match the rest of the app
pub fn initialize() {
    #[cfg(target_os = "macos")]
    if let Some(main_thread) = objc2::MainThreadMarker::new() {
        use objc2_app_kit::{
            NSAppearance, NSAppearanceCustomization, NSAppearanceNameDarkAqua, NSApplication,
        };
        // SAFETY: AppKit constant that lives for the whole app lifetime
        let dark = NSAppearance::appearanceNamed(unsafe { NSAppearanceNameDarkAqua });

        NSApplication::sharedApplication(main_thread).setAppearance(dark.as_deref());
    }
}

/// In every `open_window` call, ask Windows for a dark title bar
#[cfg_attr(not(windows), allow(unused_variables))]
pub fn prepare_window(window: &mut Window, cx: &mut App) {
    #[cfg(windows)]
    {
        use_dark_title_bar(window);
        // gpui makes the title bar follow the system again right after telling observers about a theme change.
        // Set it once more on the next turn of the event loop
        window
            .observe_window_appearance(|window, cx| {
                window
                    .spawn(cx, async |cx| {
                        cx.update(|window, _| use_dark_title_bar(window))
                    })
                    .detach();
            })
            .detach();
    }
}

pub fn add_recent_file(path: &Path, cx: &App) {
    cx.add_recent_document(path); // gpui only does this on macOS...
    #[cfg(windows)]
    {
        use std::os::windows::ffi::OsStrExt;
        use windows::Win32::UI::Shell::{SHARD_PATHW, SHAddToRecentDocs};
        let wide: Vec<u16> = path.as_os_str().encode_wide().chain([0]).collect();
        // SAFETY: NUL-terminated UTF-16 path that outlives this call
        unsafe { SHAddToRecentDocs(SHARD_PATHW.0 as u32, Some(wide.as_ptr().cast())) };
    }
}

thread_local! {
    /// Percentage on taskbar/dock
    static SHOWN_PERCENT: Cell<Option<u32>> = const { Cell::new(None) };
}

/// Shows loaded faction on either Dock icon or windows taskbar button
#[cfg_attr(not(windows), allow(unused_variables))]
pub fn show_loading_progress(fraction: Option<f64>, window: &Window) {
    let percent = fraction.map(|fraction| (fraction.clamp(0.0, 1.0) * 100.0).round() as u32);
    if SHOWN_PERCENT.replace(percent) == percent {
        return;
    }

    #[cfg(target_os = "macos")]
    set_dock_progress(percent);
    #[cfg(windows)]
    set_taskbar_progress(window, percent);
}

#[cfg(target_os = "macos")]
thread_local! {
    // top 10 crazy lines in history
    static DOCK_PROGRESS_BAR: std::cell::RefCell<Option<objc2::rc::Retained<objc2_app_kit::NSProgressIndicator>>> = const { std::cell::RefCell::new(None) };
}

#[cfg(target_os = "macos")]
fn set_dock_progress(percent: Option<u32>) {
    use objc2::{MainThreadMarker, MainThreadOnly};
    use objc2_app_kit::{
        NSApplication, NSImageView, NSProgressIndicator, NSProgressIndicatorStyle,
    };
    use objc2_foundation::{NSPoint, NSRect, NSSize};

    let Some(main_thread) = MainThreadMarker::new() else {
        return;
    };
    let app = NSApplication::sharedApplication(main_thread);
    let tile = app.dockTile();
    DOCK_PROGRESS_BAR.with_borrow_mut(|slot| match percent {
        Some(percent) => {
            let bar = slot.get_or_insert_with(|| {
                // the app icon with a progress bar along its bottom
                let size = tile.size();
                let icon = NSImageView::initWithFrame(
                    NSImageView::alloc(main_thread),
                    NSRect::new(NSPoint::new(0.0, 0.0), size),
                );
                icon.setImage(app.applicationIconImage().as_deref());
                let bar = NSProgressIndicator::initWithFrame(
                    NSProgressIndicator::alloc(main_thread),
                    NSRect::new(NSPoint::new(8.0, 4.0), NSSize::new(size.width - 16.0, 20.0)),
                );
                bar.setStyle(NSProgressIndicatorStyle::Bar);
                bar.setIndeterminate(false);
                bar.setMaxValue(100.0);
                icon.addSubview(&bar);
                tile.setContentView(Some(&icon));
                bar
            });
            bar.setDoubleValue(f64::from(percent));
        }
        None => {
            if slot.take().is_some() {
                tile.setContentView(None);
            }
        }
    });
    tile.display();
}

#[cfg(windows)]
fn set_taskbar_progress(window: &Window, percent: Option<u32>) {
    use windows::Win32::System::Com::{CLSCTX_INPROC_SERVER, CoCreateInstance};
    use windows::Win32::UI::Shell::{ITaskbarList3, TBPF_NOPROGRESS, TaskbarList};

    let Some(hwnd) = hwnd(window) else {
        return;
    };
    let show = || -> windows::core::Result<()> {
        // SAFETY: COM calls on the main thread where gpui has already initialized COM
        unsafe {
            let taskbar: ITaskbarList3 =
                CoCreateInstance(&TaskbarList, None, CLSCTX_INPROC_SERVER)?;
            taskbar.HrInit()?;
            match percent {
                Some(percent) => taskbar.SetProgressValue(hwnd, u64::from(percent), 100),
                None => taskbar.SetProgressState(hwnd, TBPF_NOPROGRESS),
            }
        }
    };
    if let Err(error) = show() {
        eprintln!("Illuminator: cannot show progress on the taskbar: {error}");
    }
}

#[cfg(windows)]
fn use_dark_title_bar(window: &Window) {
    use windows::Win32::Graphics::Dwm::{DWMWA_USE_IMMERSIVE_DARK_MODE, DwmSetWindowAttribute};
    use windows::core::BOOL;

    let Some(hwnd) = hwnd(window) else {
        return;
    };
    let dark = BOOL::from(true);
    // SAFETY: DWM reads one BOOL from a live local
    let set = unsafe {
        DwmSetWindowAttribute(
            hwnd,
            DWMWA_USE_IMMERSIVE_DARK_MODE,
            std::ptr::from_ref(&dark).cast(),
            size_of::<BOOL>() as u32,
        )
    };
    if let Err(error) = set {
        eprintln!("Illuminator: failed to darken the title bar: {error}");
    }
}

#[cfg(windows)]
fn hwnd(window: &Window) -> Option<windows::Win32::Foundation::HWND> {
    use raw_window_handle::{HasWindowHandle, RawWindowHandle};
    match HasWindowHandle::window_handle(window).ok()?.as_raw() {
        RawWindowHandle::Win32(handle) => {
            Some(windows::Win32::Foundation::HWND(handle.hwnd.get() as _))
        }
        _ => None,
    }
}
