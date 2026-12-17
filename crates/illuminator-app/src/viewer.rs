//! The main window and its state.

mod actions;
mod background;
mod export;
mod histogram_window;
mod layer_settings;
mod layers;
mod layout;
mod mouse;
mod panels;
mod playback;
mod plot_window;
mod sidebar;
mod status_bar;
mod time_series_window;
mod toolbar;

use futures::StreamExt;
use futures::channel::mpsc;
use gpui::prelude::*;
use gpui::*;
use illuminator_core::cache::VolumeCache;
use illuminator_core::colormap::Colormap;
use illuminator_core::display::{SampleKey, VolumeDisplay};
use illuminator_core::geometry::{Point3D, SlicePlane, ViewPlane};
use illuminator_core::histogram::Histogram;
use illuminator_core::loader::{LoadState, VolumeLoader};
use illuminator_core::slicer::{Coloring, SampledSlice};
use illuminator_core::suv::SuvInputs;
use std::any::TypeId;
use std::cell::Cell;
use std::collections::{HashMap, HashSet};
use std::path::PathBuf;
use std::rc::Rc;
use std::sync::Arc;
use std::time::{Duration, Instant};

use crate::command_line::{CommandLine, LayoutName};
use crate::controls::window_frame::{content_insets, draws_title_bar, title_bar_height};
use crate::controls::{
    DialogLayer, InputState, SliderEvent, SliderState, WindowFrame, h_flex, v_flex,
};
use crate::settings::{self, Settings};
use crate::shortcuts::{self, *};
use crate::ui::title_bar;
use crate::zoom::{VisibleRegion, Zoom};
use crate::{native, theme};

use self::layer_settings::WindowLimitInputs;
use self::mouse::PanDrag;
use self::playback::FrameSlider;

const SIDEBAR_WIDTH: f32 = 240.0;
const TOOLBAR_HEIGHT: f32 = 36.0;
const STATUS_BAR_HEIGHT: f32 = 24.0;
const CORNER_TEXT_FONT_SIZE: f32 = 10.0;
const STALE_OPACITY: f32 = 0.3;
/// Loads shorter than this don't show progress on the taskbar or Dock
const SLOW_LOAD: Duration = Duration::from_secs(1);

#[derive(Clone, Copy, PartialEq, Eq)]
enum SynchronizationMode {
    World,
    Normalized,
}

#[derive(Clone, PartialEq)]
struct ImageKey {
    sample_key: SampleKey,
    coloring: Coloring,
}

struct PanelImage {
    key: ImageKey,
    image: Arc<RenderImage>,
}

/// The samples behind a panel's image. A new coloring can reuse them.
struct PanelSamples {
    key: SampleKey,
    samples: Arc<SampledSlice>,
}

#[derive(Default)]
struct Panel {
    image: Option<PanelImage>,
    samples: Option<PanelSamples>,
    render_pending: bool,
}

#[derive(Debug, Clone, Copy, PartialEq)]
enum WindowPreset {
    Limits(f64, f64),
    Percentiles(f64, f64),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum WindowEdge {
    Low,
    High,
}

#[derive(Debug, Clone, Copy)]
struct WindowEdgeDrag {
    load_id: u64,
    edge: WindowEdge,
}

impl Render for WindowEdgeDrag {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        Empty
    }
}

/// The numbers for showing a layer in SUV and where they came from
#[derive(Clone, Copy)]
struct SuvSettings {
    inputs: SuvInputs,
    source: &'static str,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct HistogramKey {
    volume: u64,
    frame: usize,
}

#[derive(Default)]
struct FrameHistogram {
    key: Option<HistogramKey>,
    pending: Option<HistogramKey>,
    histogram: Option<Histogram>,
    error: Option<String>,
}

impl FrameHistogram {
    fn current(&self, key: HistogramKey) -> Option<&Histogram> {
        self.histogram.as_ref().filter(|_| self.key == Some(key))
    }

    /// Histogram of another frame from the same volume to show while `key` is counted.
    fn other_frame(&self, key: HistogramKey) -> Option<&Histogram> {
        self.histogram.as_ref().filter(|_| {
            self.key
                .is_some_and(|counted| counted.volume == key.volume && counted.frame != key.frame)
        })
    }

    fn needs_count(&self, key: HistogramKey) -> bool {
        self.pending.is_none() && self.key != Some(key)
    }

    /// Only the owning request may release pending work even after a reload.
    fn complete(
        &mut self,
        request: HistogramKey,
        current: HistogramKey,
        histogram: Result<Option<Histogram>, String>,
    ) -> bool {
        if self.pending != Some(request) {
            return false;
        }
        self.pending = None;
        if request == current || self.key != Some(current) {
            self.key = Some(request);
            (self.histogram, self.error) = match histogram {
                Ok(histogram) => (histogram, None),
                Err(error) => (None, Some(error)),
            };
        }
        true
    }
}

struct Layer {
    display: VolumeDisplay,
    panels: Vec<Panel>,
    histogram: FrameHistogram,
    time_curve: Option<TimeCurve>,
    time_curve_pending: bool,
    suv: Option<SuvSettings>,
    load_id: u64,
    scan: Option<u64>, // The `load_id` of the scan to draw this layers labels on when side by side
    visible: bool,
    opacity: f32,
    opacity_slider: Entity<SliderState>,
    _opacity_changes: Subscription,
}

impl Layer {
    fn new(load_id: u64, display: VolumeDisplay, cx: &mut Context<Viewer>) -> Self {
        let suv = match SuvInputs::from_sidecar(display.volume().path()) {
            Some(Ok(inputs)) => Some(SuvSettings {
                inputs,
                source: "from sidecar",
            }),
            Some(Err(error)) => {
                eprintln!("Illuminator: {error}");
                None
            }
            None => None,
        };
        let opacity = cx.global::<Settings>().default_opacity.clamp(0.0, 1.0);
        let (opacity_slider, opacity_changes) = opacity_slider(load_id, opacity, cx);
        Self {
            display,
            panels: Vec::new(),
            histogram: FrameHistogram::default(),
            time_curve: None,
            time_curve_pending: false,
            suv,
            load_id,
            scan: None,
            visible: true,
            opacity,
            opacity_slider,
            _opacity_changes: opacity_changes,
        }
    }

    fn histogram_key(&self) -> HistogramKey {
        HistogramKey {
            volume: self.display.volume().id(),
            frame: self.display.frame(),
        }
    }

    fn current_histogram(&self) -> Option<&Histogram> {
        self.histogram.current(self.histogram_key())
    }

    /// Histogram the side bar draws.
    fn shown_histogram(&self) -> Option<&Histogram> {
        let key = self.histogram_key();
        self.histogram
            .current(key)
            .or_else(|| self.histogram.other_frame(key))
    }

    fn panel(&self, slot: usize) -> Option<&Panel> {
        self.panels.get(slot)
    }

    fn panel_mut(&mut self, slot: usize) -> &mut Panel {
        if self.panels.len() <= slot {
            self.panels.resize_with(slot + 1, Panel::default);
        }
        &mut self.panels[slot]
    }
}

/// One visible image panel
struct View {
    origin: Point<f32>,
    size: Size<f32>,
    axis: ViewPlane,
    base_layer: usize,
    layers: Vec<usize>,
    image_pixels: (usize, usize),
    image_size: Size<f32>,
    zoom: Zoom,
    fit_scale: (f64, f64),
    visible_region: VisibleRegion,
    mip: bool,
    slot: usize,
    plane: SlicePlane,
    lightbox_slice: Option<usize>,
    shows_cursor_slice: bool,
}

impl View {
    /// Where the image starts inside of the view
    fn image_offset(&self) -> Point<f32> {
        point(
            (self.size.width - self.image_size.width) / 2.0,
            (self.size.height - self.image_size.height) / 2.0,
        )
    }
}

pub(super) struct TimeCurve {
    volume: u64,
    voxel: [usize; 3],
    pub values: Vec<f64>,
}

struct ViewHit {
    base: usize,
    axis: ViewPlane,
    mip: bool,
    s: f64,
    t: f64,
    view_position: (f64, f64),
    image_size: Size<f32>,
    fit: (f64, f64),
    plane: SlicePlane,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum CornerTextLevel {
    /// Only images
    Off,
    /// letters + slice number
    Minimal,
    Full,
}

impl CornerTextLevel {
    fn next(self) -> Self {
        match self {
            Self::Off => Self::Minimal,
            Self::Minimal => Self::Full,
            Self::Full => Self::Off,
        }
    }

    fn name(self) -> &'static str {
        match self {
            Self::Off => "off",
            Self::Minimal => "minimal",
            Self::Full => "all",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Layout {
    Orthogonal,
    Compare,
    Grid(ViewPlane),
    Single {
        axis: ViewPlane,
        layer: Option<usize>,
    },
    Lightbox(ViewPlane),
}

impl Layout {
    fn is_overlaid(self) -> bool {
        matches!(
            self,
            Self::Orthogonal | Self::Single { layer: None, .. } | Self::Lightbox(_)
        )
    }

    fn axis(self) -> Option<ViewPlane> {
        match self {
            Self::Grid(axis) | Self::Single { axis, .. } | Self::Lightbox(axis) => Some(axis),
            Self::Orthogonal | Self::Compare => None,
        }
    }

    fn with_axis(self, axis: ViewPlane) -> Self {
        match self {
            Self::Grid(_) => Self::Grid(axis),
            Self::Single { layer, .. } => Self::Single { axis, layer },
            Self::Lightbox(_) => Self::Lightbox(axis),
            other => other,
        }
    }

    fn same_variant(self, other: Self) -> bool {
        std::mem::discriminant(&self) == std::mem::discriminant(&other)
    }
}

pub struct Viewer {
    cache: Arc<VolumeCache>,
    loader: VolumeLoader,
    layers: Vec<Layer>,
    cursor_synchronization: bool,
    sync_mode: SynchronizationMode,
    radiological: bool,
    show_crosshair: bool,
    show_mip: bool,
    show_sidebar: bool,
    frame: usize,
    frame_slider: Option<FrameSlider>,
    frame_input: Entity<InputState>,
    folded_sections: HashSet<&'static str>,
    playback_task: Option<Task<()>>,
    playback_frames_per_second: u32,
    time_curve_bounds: Rc<Cell<Bounds<Pixels>>>,
    lightbox_grid: (usize, usize),
    lightbox_step: usize,
    window_drag: Option<(usize, Point<Pixels>)>,
    limit_inputs: WindowLimitInputs,
    zoom: [Zoom; 3],
    pan_drag: Option<PanDrag>,
    scroll_remainder: f32,
    active_panel: (usize, ViewPlane),
    focus_handle: FocusHandle,
    layout: Layout,
    previous_layout: Layout,
    hovered_point: Option<Point3D>,
    selected_layer: usize,
    dialog_layer: Entity<DialogLayer>,
    corner_text: CornerTextLevel,
    pending_reloads: HashMap<u64, u64>,
    label_map_loads: HashMap<u64, Option<u64>>,
    requested_colormaps: HashMap<u64, Colormap>,
    released_images: Vec<Arc<RenderImage>>,
    plot_windows: HashMap<TypeId, AnyWindowHandle>,
    loading_since: Option<Instant>,
    _loader_events: Task<()>,
    _open_requests: Task<()>,
}

impl Viewer {
    pub fn new(
        cache: Arc<VolumeCache>,
        command_line: CommandLine,
        mut open_requests: mpsc::UnboundedReceiver<Vec<PathBuf>>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let (change_sender, mut change_receiver) = mpsc::unbounded::<()>();
        let loader = VolumeLoader::new(Arc::clone(&cache), move || {
            let _ = change_sender.unbounded_send(());
        });
        let mut requested_colormaps = HashMap::new();
        let default_layout = if command_line.files.len() > 1 {
            // default to "compare" when more than one file is loaded at once (in a new instance/window)
            LayoutName::Compare
        } else {
            LayoutName::Orthogonal
        };
        let mut scan_ids = Vec::new();
        for (file, colormap) in command_line.files.into_iter().zip(command_line.colormaps) {
            let load_id = loader.enqueue(file);
            scan_ids.push(load_id);
            if let Some(colormap) = colormap {
                requested_colormaps.insert(load_id, colormap);
            }
        }
        let label_map_loads = command_line
            .labels
            .into_iter()
            .zip(command_line.label_scans)
            .map(|(file, scan)| (loader.enqueue(file), scan.map(|scan| scan_ids[scan])))
            .collect();
        let axis = command_line.plane.map_or(ViewPlane::Axial, ViewPlane::from);
        let layout = match command_line.layout.unwrap_or(default_layout) {
            LayoutName::Orthogonal => Layout::Orthogonal,
            LayoutName::Compare => Layout::Compare,
            LayoutName::Grid => Layout::Grid(axis),
            LayoutName::Single => Layout::Single { axis, layer: None },
            LayoutName::Lightbox => Layout::Lightbox(axis),
        };
        let loader_events = cx.spawn_in(window, async move |this, cx| {
            while change_receiver.next().await.is_some() {
                while change_receiver.try_recv().is_ok() {}
                if this
                    .update_in(cx, |viewer, window, cx| {
                        viewer.receive_loaded_volumes(window, cx)
                    })
                    .is_err()
                {
                    break; // viewer is gone here
                }
            }
        });
        let open_requests = cx.spawn_in(window, async move |this, cx| {
            while let Some(paths) = open_requests.next().await {
                let delivered = this.update_in(cx, |viewer, window, cx| {
                    let empty = viewer.layers.is_empty() && viewer.loader.statuses().is_empty();
                    if paths.len() > 1 && empty && viewer.layout == Layout::Orthogonal {
                        viewer.set_layout(Layout::Compare, cx);
                    }
                    for path in paths {
                        viewer.loader.enqueue(path);
                    }
                    // brings the window to the front.
                    // macOS note: it does that itself for files from Finder and the Dock, we shouldnt force it
                    if cfg!(not(target_os = "macos")) {
                        window.activate_window();
                    }
                });
                if delivered.is_err() {
                    break;
                }
            }
        });
        let focus_handle = cx.focus_handle();
        focus_handle.focus(window, cx);
        let limit_inputs = WindowLimitInputs::new(window, cx);
        let frame_input = cx.new(|cx| InputState::new(window, cx));
        cx.subscribe_in(&frame_input, window, Self::handle_frame_input)
            .detach();
        // redraws views when a setting is changed
        cx.observe_global::<Settings>(|_, cx| cx.notify()).detach();
        Self {
            cache,
            loader,
            layers: Vec::new(),
            cursor_synchronization: true,
            sync_mode: SynchronizationMode::World,
            radiological: true,
            show_crosshair: true,
            show_mip: command_line.mip,
            show_sidebar: true,
            frame: 0,
            frame_slider: None,
            frame_input,
            folded_sections: HashSet::new(),
            playback_task: None,
            playback_frames_per_second: 5,
            time_curve_bounds: Rc::default(),
            lightbox_grid: (4, 3),
            lightbox_step: 1,
            window_drag: None,
            limit_inputs,
            zoom: Default::default(),
            pan_drag: None,
            scroll_remainder: 0.0,
            active_panel: (0, axis),
            focus_handle,
            layout,
            previous_layout: Layout::Orthogonal,
            hovered_point: None,
            selected_layer: 0,
            dialog_layer: cx.new(DialogLayer::new),
            corner_text: CornerTextLevel::Full,
            pending_reloads: HashMap::new(),
            label_map_loads,
            requested_colormaps,
            released_images: Vec::new(),
            plot_windows: HashMap::new(),
            loading_since: None,
            _loader_events: loader_events,
            _open_requests: open_requests,
        }
    }

    fn receive_loaded_volumes(&mut self, window: &Window, cx: &mut Context<Self>) {
        let mut added = false;
        for loaded in self.loader.take_completed() {
            let load_id = loaded.load_id;
            let replaced_load_id = self.pending_reloads.remove(&load_id);
            match VolumeDisplay::new(loaded) {
                Ok(display) => {
                    match replaced_load_id {
                        Some(old_id) => self.replace_layer(old_id, display),
                        None => {
                            settings::add_recent_file(display.volume().path(), cx);
                            self.add_layer(load_id, display, cx)
                        }
                    }
                    added = true;
                }
                Err(error) => eprintln!("Illuminator: {error}"),
            }
        }
        // report failed loads once, then drop all finished loads, so the sidebar only lists running ones
        for status in self.loader.statuses() {
            if let LoadState::Failed(error) = &status.state {
                eprintln!("Illuminator: {}: {error}", status.path.display());
            }
        }
        self.loader.dismiss_finished();
        if added {
            self.update_frame_slider(cx);
            self.synchronize_cursors_from_first();
        }
        self.show_loading_progress(window);
        cx.notify();
    }

    /// The average progress of the running loads, once they have taken a while
    fn show_loading_progress(&mut self, window: &Window) {
        let statuses = self.loader.statuses(); // finished ones were just dismissed
        let fraction = if statuses.is_empty() {
            self.loading_since = None;
            None
        } else {
            let since = *self.loading_since.get_or_insert_with(Instant::now);
            let total: f64 = statuses.iter().map(|status| status.progress).sum();
            (since.elapsed() >= SLOW_LOAD).then(|| total / statuses.len() as f64)
        };
        native::show_loading_progress(fraction, window);
    }

    fn active_panel(&self) -> Option<(usize, ViewPlane)> {
        let (index, axis) = self.active_panel;
        (index < self.layers.len()).then(|| (self.base_layer(index), axis))
    }

    fn selected_layer(&self) -> Option<usize> {
        (self.selected_layer < self.layers.len()).then_some(self.selected_layer)
    }

    /// The plane of the layout or of the active view when the layout shows all three.
    fn current_axis(&self) -> ViewPlane {
        self.layout.axis().unwrap_or(self.active_panel.1)
    }

    /// Changes the selected layer and redraws.
    fn update_selected(&mut self, cx: &mut Context<Self>, update: impl FnOnce(&mut Layer)) {
        if let Some(index) = self.selected_layer() {
            update(&mut self.layers[index]);
            cx.notify();
        }
    }

    fn layer_by_id(&mut self, load_id: u64) -> Option<&mut Layer> {
        self.layers
            .iter_mut()
            .find(|layer| layer.load_id == load_id)
    }

    fn select(&mut self, index: usize, cx: &mut Context<Self>) {
        if index < self.layers.len() {
            self.selected_layer = index;
            if !self.layout.is_overlaid() {
                self.active_panel.0 = index;
            }
            cx.notify();
        }
    }

    fn set_layout(&mut self, layout: Layout, cx: &mut Context<Self>) {
        if !matches!(self.layout, Layout::Single { .. }) {
            self.previous_layout = self.layout;
        }
        self.layout = layout;
        let base = match layout {
            Layout::Single {
                layer: Some(layer), ..
            } => layer,
            _ if layout.is_overlaid() => 0,
            _ => self.selected_layer,
        };
        self.active_panel = (base, self.current_axis());
        self.synchronize_cursors_from_first();
        cx.notify();
    }

    fn toggle_playback(&mut self, _: &TogglePlayback, window: &mut Window, cx: &mut Context<Self>) {
        if self.playback_task.take().is_none() {
            self.start_playback(window, cx);
        }
        cx.notify();
    }

    fn open_files(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let mut dialog = rfd::AsyncFileDialog::new().set_parent(&*window);
        if let Some(directory) = self.selected_volume_directory() {
            dialog = dialog.set_directory(directory);
        }
        cx.spawn(async move |this, cx| {
            let Some(files) = dialog.pick_files().await else {
                return; // cancelled
            };
            let _ = this.update(cx, |viewer, _| {
                for file in files {
                    viewer.loader.enqueue(file.path().to_path_buf());
                }
            });
        })
        .detach();
    }

    /// directory that holds the selected layers volume. `None` if nothing is loaded.
    fn selected_volume_directory(&self) -> Option<PathBuf> {
        let layer = &self.layers[self.selected_layer()?];
        // volume from cli can have a relative path
        let path = std::path::absolute(layer.display.volume().path()).ok()?;
        path.parent().map(PathBuf::from)
    }

    fn modify_display(
        &mut self,
        index: usize,
        modification: impl FnOnce(&mut VolumeDisplay) -> illuminator_core::Result<()>,
        cx: &mut Context<Self>,
    ) {
        if let Err(error) = modification(&mut self.layers[index].display) {
            eprintln!("Illuminator: layer {}: {error}", index + 1);
        }
        self.synchronize_cursors_from(index);
        cx.notify();
    }

    /// Moves all layers drawn in the view of layer `base` to `cursor`
    fn move_stack(&mut self, base: usize, cursor: Point3D) {
        for index in self.stack(base) {
            self.layers[index].display.set_cursor(cursor);
        }
    }

    fn synchronize_cursors_from(&mut self, active: usize) {
        let base = self.base_layer(active);
        self.move_stack(base, self.layers[active].display.cursor());
        let source = &self.layers[base].display;
        let (cursor, fraction) = (source.cursor(), source.normalized_cursor());
        let in_world = self.sync_mode == SynchronizationMode::World;
        if !self.cursor_synchronization || (in_world && !source.world_linked()) {
            return;
        }
        for other in self.base_layers() {
            let display = &mut self.layers[other].display;
            if other == base || (in_world && !display.world_linked()) {
                continue;
            }
            if in_world {
                display.set_cursor(cursor);
            } else {
                display.set_normalized_cursor(fraction);
            }
            let cursor = display.cursor();
            self.move_stack(other, cursor);
        }
    }

    /// Links all layers in world coordinates, at the position of the selected one
    fn synchronize_all_layers(&mut self, cx: &mut Context<Self>) {
        let Some(selected) = self.selected_layer() else {
            return;
        };
        for (index, layer) in self.layers.iter_mut().enumerate() {
            if let Err(error) = layer.display.link_to_world() {
                eprintln!("Illuminator layer {}: {error}", index + 1);
            }
        }
        self.cursor_synchronization = true;
        self.sync_mode = SynchronizationMode::World;

        if self.layers[selected].display.world_linked() {
            self.synchronize_cursors_from(selected);
        } else {
            self.synchronize_cursors_from_first();
        }
        cx.notify();
    }

    fn synchronize_cursors_from_first(&mut self) {
        let bases = self.base_layers();
        for &base in &bases {
            self.move_stack(base, self.layers[base].display.cursor());
        }
        let reference_layer = bases.into_iter().find(|&base| {
            self.sync_mode == SynchronizationMode::Normalized
                || self.layers[base].display.world_linked()
        });
        if let Some(reference_layer) = reference_layer {
            self.synchronize_cursors_from(reference_layer);
        }
    }

    /// Where the views are in the window.
    fn view_area(&self, window: &Window) -> Bounds<f32> {
        let viewport = window.viewport_size();
        let frame = window_insets(window);
        let top = frame.top + f32::from(title_bar_height(window)) + TOOLBAR_HEIGHT;
        let sidebar = if self.show_sidebar {
            SIDEBAR_WIDTH
        } else {
            0.0
        };
        Bounds {
            origin: point(frame.left, top),
            size: size(
                (f32::from(viewport.width) - frame.left - frame.right - sidebar).max(0.0),
                (f32::from(viewport.height) - top - STATUS_BAR_HEIGHT - frame.bottom).max(0.0),
            ),
        }
    }
}

impl Render for Viewer {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        for image in self.released_images.drain(..) {
            cx.drop_image(image, Some(window));
        }
        self.schedule_renders(window, cx);
        self.schedule_histogram(cx);
        self.schedule_time_curve(cx);
        self.refresh_window_limit_inputs(window, cx);
        self.frame_input.update(cx, |input, cx| {
            input.show((self.frame + 1).to_string(), window, cx)
        });

        let root = theme::window_root(v_flex(), cx)
            .track_focus(&self.focus_handle)
            .key_context(shortcuts::VIEWER_CONTEXT)
            .on_action(cx.listener(Self::close_window))
            .on_action(cx.listener(Self::open_files_action))
            .on_action(cx.listener(Self::next_slice))
            .on_action(cx.listener(Self::previous_slice))
            .on_action(cx.listener(Self::next_slice_page))
            .on_action(cx.listener(Self::previous_slice_page))
            .on_action(cx.listener(Self::next_frame))
            .on_action(cx.listener(Self::previous_frame))
            .on_action(cx.listener(Self::toggle_playback))
            .on_action(cx.listener(Self::center_cursor))
            .on_action(cx.listener(Self::open_position_form))
            .on_action(cx.listener(Self::fit_window_action))
            .on_action(cx.listener(Self::next_colormap))
            .on_action(cx.listener(Self::toggle_label_mode))
            .on_action(cx.listener(Self::toggle_outline))
            .on_action(cx.listener(Self::toggle_overlay))
            .on_action(cx.listener(Self::layout_orthogonal))
            .on_action(cx.listener(Self::layout_compare))
            .on_action(cx.listener(Self::layout_grid))
            .on_action(cx.listener(Self::layout_single))
            .on_action(cx.listener(Self::layout_lightbox))
            .on_action(cx.listener(Self::copy_screenshot))
            .on_action(cx.listener(Self::save_screenshot))
            .on_action(cx.listener(Self::close_selected))
            .on_action(cx.listener(Self::reload_selected))
            .on_action(cx.listener(Self::move_selected_up))
            .on_action(cx.listener(Self::move_selected_down))
            .on_action(cx.listener(Self::toggle_layer_visibility))
            .on_action(cx.listener(Self::next_layer))
            .on_action(cx.listener(Self::previous_layer))
            .on_action(cx.listener(Self::toggle_curson_synchronization))
            .on_action(cx.listener(Self::toggle_radiological))
            .on_action(cx.listener(Self::toggle_crosshair))
            .on_action(cx.listener(Self::cycle_corner_text))
            .on_action(cx.listener(Self::toggle_mip))
            .on_action(cx.listener(Self::show_help))
            .on_action(cx.listener(Self::show_histogram))
            .on_action(cx.listener(Self::show_time_series))
            .on_action(cx.listener(Self::zoom_in))
            .on_action(cx.listener(Self::zoom_out))
            .on_action(cx.listener(Self::reset_zoom))
            .on_action(cx.listener(Self::apply_window_preset_action))
            .on_action(cx.listener(Self::open_recent))
            .on_drop(cx.listener(|viewer, paths: &ExternalPaths, _, _| {
                for path in paths.paths() {
                    viewer.loader.enqueue(path.clone());
                }
            }))
            .when(draws_title_bar(window), |root| {
                root.child(title_bar("Illuminator"))
            })
            .child(self.render_toolbar(window, cx))
            .child(
                h_flex()
                    .flex_1()
                    .min_h_0()
                    .child(self.render_panels(window, cx))
                    .when(self.show_sidebar, |content| {
                        content.child(self.render_sidebar(cx))
                    }),
            )
            .child(self.render_status_bar(cx))
            .child(self.dialog_layer.clone());
        WindowFrame::new(root)
    }
}

/// How far the content is from each edge of the window.
fn window_insets(window: &Window) -> Edges<f32> {
    content_insets(window).map(|inset| f32::from(*inset))
}

fn opacity_slider(
    load_id: u64,
    opacity: f32,
    cx: &mut Context<Viewer>,
) -> (Entity<SliderState>, Subscription) {
    let state = cx.new(|_| {
        SliderState::new()
            .min(0.0)
            .max(100.0)
            .step(5.0)
            .default_value(opacity * 100.0)
    });
    let changes = cx.subscribe(&state, move |viewer, _, event: &SliderEvent, cx| {
        if let SliderEvent::Change(value) = event
            && let Some(layer) = viewer.layer_by_id(load_id)
        {
            layer.opacity = *value / 100.0;
            cx.notify();
        }
    });
    (state, changes)
}

#[cfg(test)]
mod tests {
    use super::{FrameHistogram, Histogram, HistogramKey, Layout, ViewPlane};

    fn histogram(minimum: f64) -> Histogram {
        Histogram {
            minimum,
            maximum: minimum + 2.0,
            counts: vec![1, 1],
        }
    }

    #[test]
    fn histogram_cache_requires_current_volume_and_frame() {
        let key = HistogramKey {
            volume: 1,
            frame: 0,
        };
        let mut cache = FrameHistogram {
            pending: Some(key),
            ..Default::default()
        };
        assert!(cache.complete(key, key, Ok(Some(histogram(0.0)))));
        assert!(cache.current(key).is_some());
        assert!(!cache.needs_count(key));
        for current in [
            HistogramKey { volume: 2, ..key },
            HistogramKey { frame: 1, ..key },
        ] {
            assert!(cache.current(current).is_none());
            assert!(cache.needs_count(current));
        }
    }

    #[test]
    fn obsolete_histogram_completion_wakes_replacement_work() {
        let old = HistogramKey {
            volume: 1,
            frame: 0,
        };
        for current in [
            HistogramKey { volume: 2, ..old },
            HistogramKey { frame: 1, ..old },
        ] {
            let mut cache = FrameHistogram {
                pending: Some(old),
                ..Default::default()
            };
            assert!(!cache.needs_count(current));
            assert!(cache.complete(old, current, Ok(Some(histogram(0.0)))));
            assert!(cache.pending.is_none());
            assert!(cache.current(current).is_none());
            assert!(cache.needs_count(current));
        }
    }

    #[test]
    fn pre_reload_completion_cannot_release_or_replace_newer_work() {
        let old = HistogramKey {
            volume: 1,
            frame: 0,
        };
        let current = HistogramKey {
            volume: 2,
            frame: 0,
        };
        let mut cache = FrameHistogram {
            pending: Some(current),
            ..Default::default()
        };
        assert!(!cache.complete(old, current, Ok(Some(histogram(0.0)))));
        assert_eq!(cache.pending, Some(current));
        assert!(!cache.needs_count(current));
        assert!(cache.complete(current, current, Ok(Some(histogram(100.0)))));
        assert!(!cache.complete(old, current, Ok(Some(histogram(0.0)))));
        assert_eq!(cache.current(current).unwrap().minimum, 100.0);
    }

    #[test]
    fn empty_histogram_result_is_not_recounted_on_every_redraw() {
        let key = HistogramKey {
            volume: 1,
            frame: 0,
        };
        let mut cache = FrameHistogram {
            pending: Some(key),
            ..Default::default()
        };
        assert!(cache.complete(key, key, Ok(None)));
        assert!(cache.current(key).is_none());
        assert!(!cache.needs_count(key));
    }

    #[test]
    fn failed_count_keeps_its_error_for_the_frame() {
        let key = HistogramKey {
            volume: 1,
            frame: 0,
        };
        let mut cache = FrameHistogram {
            pending: Some(key),
            ..Default::default()
        };
        assert!(cache.complete(key, key, Err("too narrow".into())));
        assert!(cache.current(key).is_none());
        assert_eq!(cache.error.as_deref(), Some("too narrow"));
        assert!(!cache.needs_count(key));
        cache.pending = Some(key);
        assert!(cache.complete(key, key, Ok(Some(histogram(0.0)))));
        assert!(cache.error.is_none());
    }

    #[test]
    fn layouts_know_their_plane() {
        let grid = Layout::Grid(ViewPlane::Axial);
        assert_eq!(
            grid.with_axis(ViewPlane::Coronal),
            Layout::Grid(ViewPlane::Coronal)
        );
        assert!(grid.same_variant(Layout::Grid(ViewPlane::Sagittal)));
        assert!(!grid.same_variant(Layout::Orthogonal));
        assert_eq!(
            Layout::Orthogonal.with_axis(ViewPlane::Coronal),
            Layout::Orthogonal
        );
        let single = |layer| Layout::Single {
            axis: ViewPlane::Axial,
            layer,
        };
        assert!(single(None).is_overlaid());
        assert!(!single(Some(1)).is_overlaid());
        let lightbox = Layout::Lightbox(ViewPlane::Axial);
        assert!(lightbox.is_overlaid());
        assert_eq!(
            lightbox.with_axis(ViewPlane::Sagittal),
            Layout::Lightbox(ViewPlane::Sagittal)
        );
    }
}
