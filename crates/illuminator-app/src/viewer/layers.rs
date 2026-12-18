//! Adding, closing, moving, and reloading layers. One layer's contrast and SUV.

use gpui::{
    AppContext, Bounds, Context, DismissEvent, EventEmitter, Focusable, Pixels, Point, Window, px,
};
use illuminator_core::display::VolumeDisplay;
use illuminator_core::geometry::Point3D;
use illuminator_core::histogram::Histogram;
use illuminator_core::suv::SuvInputs;
use std::cmp::Ordering;

use crate::label_statistics::{LabelStatisticsView, LayerSnapshot};
use crate::position_dialog::PositionDialog;
use crate::settings::Settings;
use crate::shortcuts::GoToPosition;
use crate::suv_form::SuvForm;

use super::{
    FrameHistogram, Layer, Layout, Panel, SuvSettings, Viewer, WindowEdge, WindowEdgeDrag,
    WindowPreset,
};

impl Viewer {
    pub(super) fn remap_layer_indices(&mut self, new_index: impl Fn(usize) -> Option<usize>) {
        let count = self.layers.len();
        if self.selected_layer < count {
            // a removed selected layer passes the selection to the one before it
            self.selected_layer =
                new_index(self.selected_layer).unwrap_or(self.selected_layer.saturating_sub(1));
        }
        if !self.layout.is_overlaid() && self.active_panel.0 < count {
            self.active_panel.0 = new_index(self.active_panel.0).unwrap_or(self.selected_layer);
        }
        if let Layout::Single {
            axis,
            layer: Some(layer),
        } = self.layout
            && layer < count
        {
            self.layout = match new_index(layer) {
                Some(layer) => Layout::Single {
                    axis,
                    layer: Some(layer),
                },
                None => self.previous_layout,
            };
        }
    }

    pub(super) fn close_layer(&mut self, index: usize, cx: &mut Context<Self>) {
        if index >= self.layers.len() {
            return;
        }
        self.remap_layer_indices(|other| match other.cmp(&index) {
            Ordering::Less => Some(other),
            Ordering::Equal => None,
            Ordering::Greater => Some(other - 1),
        });
        let layer = self.layers.remove(index);
        self.release_panels(layer.panels);
        self.update_frame_slider(cx);
        self.synchronize_cursors_from_first();
        cx.notify();
    }

    pub(super) fn move_layer(&mut self, from: usize, to: usize, cx: &mut Context<Self>) {
        let count = self.layers.len();
        if from >= count || to >= count || from == to {
            return;
        }
        self.remap_layer_indices(|index| Some(index_after_move(index, from, to)));
        let layer = self.layers.remove(from);
        self.layers.insert(to, layer);
        self.synchronize_cursors_from_first();
        cx.notify();
    }

    pub(super) fn reload_layer(&mut self, index: usize) {
        let Some(layer) = self.layers.get(index) else {
            return;
        };
        let path = layer.display.volume().path().to_path_buf();
        let load_id = self.loader.enqueue(path);
        self.pending_reloads.insert(load_id, layer.load_id);
    }

    pub(super) fn add_layer(
        &mut self,
        load_id: u64,
        mut display: VolumeDisplay,
        cx: &mut Context<Self>,
    ) {
        if let Err(error) = display.set_frame(self.frame) {
            eprintln!("Illuminator: {}: {error}", display.name());
        }
        display.colormap = self
            .requested_colormaps
            .remove(&load_id)
            .unwrap_or_else(|| cx.global::<Settings>().default_colormap());
        let label_map = self.label_map_loads.remove(&load_id);
        if label_map.is_some()
            && let Err(error) = display.set_label_mode(true)
        {
            eprintln!("Illuminator: {}: {error}", display.name());
        }
        let insertion_index = self
            .layers
            .iter()
            .rposition(|layer| layer.load_id < load_id)
            .map_or(0, |index| index + 1);
        self.remap_layer_indices(|index| {
            Some(if index >= insertion_index {
                index + 1
            } else {
                index
            })
        });
        let mut layer = Layer::new(load_id, display, cx);
        layer.scan = label_map.flatten();
        self.layers.insert(insertion_index, layer);
    }

    /// Draws the labels of layer `index` on the scan with the load_id `scan` when side by side
    pub(super) fn put_on_scan(&mut self, index: usize, scan: Option<u64>, cx: &mut Context<Self>) {
        self.layers[index].scan = scan;
        self.synchronize_cursors_from(self.base_layer(index));
        cx.notify();
    }

    pub(super) fn replace_layer(&mut self, load_id: u64, mut display: VolumeDisplay) {
        let Some(layer) = self.layer_by_id(load_id) else {
            return;
        };
        let settings_copied = display.copy_settings_from(&layer.display);
        let name = display.name();
        layer.display = display;
        layer.histogram = FrameHistogram::default();
        let panels = std::mem::take(&mut layer.panels);
        self.release_panels(panels);
        if let Err(error) = settings_copied {
            eprintln!("Illuminator: {name}: {error}");
        }
    }

    pub(super) fn release_panels(&mut self, panels: Vec<Panel>) {
        self.released_images.extend(
            panels
                .into_iter()
                .filter_map(|panel| panel.image)
                .map(|image| image.image),
        );
    }

    pub(super) fn fit_window(&mut self, index: usize, cx: &mut Context<Self>) {
        self.modify_display(index, VolumeDisplay::fit_window_to_range, cx);
    }

    /// Moves one window edge to the value under the mouse in the histogram
    pub(super) fn drag_window_edge(
        &mut self,
        drag: WindowEdgeDrag,
        position: Point<Pixels>,
        bounds: Bounds<Pixels>,
        cx: &mut Context<Self>,
    ) {
        let Some(layer) = self.layer_by_id(drag.load_id) else {
            return;
        };
        let Some(histogram) = layer.shown_histogram().map(Histogram::zoomed) else {
            return;
        };
        if bounds.size.width <= px(0.0) {
            return;
        }
        let fraction =
            f64::from(f32::from(position.x - bounds.left()) / f32::from(bounds.size.width));
        let value = histogram.minimum + fraction * (histogram.maximum - histogram.minimum);
        self.move_window_edge(drag, value, cx);
    }

    /// Moves the window of a layer to `value`.
    pub(super) fn move_window_edge(
        &mut self,
        drag: WindowEdgeDrag,
        value: f64,
        cx: &mut Context<Self>,
    ) {
        let Some(layer) = self.layer_by_id(drag.load_id) else {
            return;
        };
        let (low, high) = layer.display.window_limits();
        match drag.edge {
            WindowEdge::Low => layer.display.set_window_limits(value, high),
            WindowEdge::High => layer.display.set_window_limits(low, value),
        }
        cx.notify();
    }

    pub(super) fn apply_window_preset(
        &mut self,
        load_id: u64,
        preset: WindowPreset,
        cx: &mut Context<Self>,
    ) {
        let Some(layer) = self.layer_by_id(load_id) else {
            return;
        };
        let limits = match preset {
            WindowPreset::Limits(low, high) => Some((low, high)),
            WindowPreset::Percentiles(low, high) => layer
                .current_histogram()
                .map(|histogram| (histogram.percentile(low), histogram.percentile(high))),
        };
        if let Some((low, high)) = limits {
            layer.display.set_window_limits(low, high);
            cx.notify();
        }
    }

    pub(super) fn set_suv_enabled(&mut self, index: usize, enabled: bool, cx: &mut Context<Self>) {
        let layer = &mut self.layers[index];
        let scale = match (enabled, layer.suv) {
            (false, _) => 1.0,
            (true, Some(suv)) => match suv.inputs.conversion_factor() {
                Ok(factor) => factor,
                Err(error) => {
                    eprintln!("Illuminator: {error}");
                    return;
                }
            },
            (true, None) => return,
        };
        if let Err(error) = layer.display.set_scale(scale) {
            eprintln!("Illuminator: {}: {error}", layer.display.name());
        }
        cx.notify();
    }

    pub fn set_suv_inputs(&mut self, load_id: u64, inputs: SuvInputs, cx: &mut Context<Self>) {
        if let Some(index) = self
            .layers
            .iter()
            .position(|layer| layer.load_id == load_id)
        {
            self.layers[index].suv = Some(SuvSettings {
                inputs,
                source: "manual entry",
            });
            self.set_suv_enabled(index, true, cx);
        }
    }

    pub(super) fn open_suv_form(
        &mut self,
        index: usize,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let layer = &self.layers[index];
        let (load_id, existing_inputs) = (layer.load_id, layer.suv.map(|suv| suv.inputs));
        let viewer = cx.entity().downgrade();
        let form = cx.new(|cx| SuvForm::new(load_id, existing_inputs, viewer, window, cx));
        self.dialog_layer.update(cx, |layer, cx| {
            layer.open_view("SUV", px(420.0), form.clone(), window, cx)
        });
        form.focus_handle(cx).focus(window, cx);
    }

    pub(super) fn open_position_form(
        &mut self,
        _: &GoToPosition,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(index) = self.selected_layer() else {
            return;
        };
        let current = self.layers[index].display.cursor();
        let viewer = cx.entity().downgrade();
        let form = cx.new(|cx| PositionDialog::new(current, viewer, window, cx));
        self.dialog_layer.update(cx, |layer, cx| {
            layer.open_view("Go to position", px(380.0), form.clone(), window, cx)
        });
        form.focus_handle(cx).focus(window, cx);
    }

    /// Moves the crosshair of the selected layer.
    /// False if `position` is outside its view
    pub fn go_to_position(&mut self, position: Point3D, cx: &mut Context<Self>) -> bool {
        let Some(index) = self.selected_layer() else {
            return false;
        };
        let base = self.base_layer(index);
        let moved = self.layers[base].display.go_to(position);
        if moved {
            self.synchronize_cursors_from(base);
            cx.notify();
        }
        moved
    }

    pub(super) fn show_statistics(
        &mut self,
        index: usize,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let snapshot = |layer: &Layer| LayerSnapshot {
            name: layer.display.name().into(),
            volume: layer.display.shared_volume(),
            geometry: layer.display.geometry().clone(),
            frame: layer.display.frame(),
        };
        let labels = snapshot(&self.layers[index]);
        let mut scans: Vec<usize> = (0..self.layers.len())
            .filter(|&other| other != index && !self.layers[other].display.label_mode())
            .collect();
        scans.sort_by_key(|&other| self.scan_of(index) != Some(other));
        let candidates = scans
            .into_iter()
            .map(|other| snapshot(&self.layers[other]))
            .collect();
        let view = cx.new(|cx| LabelStatisticsView::new(labels, candidates, cx));
        self.dialog_layer.update(cx, |layer, cx| {
            layer.open_view("Label statistics", px(700.0), view, window, cx)
        });
    }
}

impl EventEmitter<DismissEvent> for LabelStatisticsView {}

/// Where the item at `index` ends up when the item at `from` is moved to `to`
fn index_after_move(index: usize, from: usize, to: usize) -> usize {
    if index == from {
        to
    } else if from < index && index <= to {
        index - 1
    } else if to <= index && index < from {
        index + 1
    } else {
        index
    }
}

#[cfg(test)]
mod tests {
    use super::index_after_move;

    #[test]
    fn moving_shifts_the_items_between() {
        let after = |from, to| {
            (0..4)
                .map(|index| index_after_move(index, from, to))
                .collect::<Vec<_>>()
        };
        assert_eq!(after(0, 2), [2, 0, 1, 3]);
        assert_eq!(after(2, 0), [1, 2, 0, 3]);
        assert_eq!(after(1, 1), [0, 1, 2, 3]);
    }
}
