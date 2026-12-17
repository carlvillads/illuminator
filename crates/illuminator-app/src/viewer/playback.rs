//! 4D time series, frame slider, playback.

use gpui::{
    AppContext, AsyncWindowContext, Context, Entity, Pixels, Subscription, WeakEntity, Window, px,
};
use illuminator_core::geometry::ViewPlane;

use crate::controls::{InputEvent, InputState, SliderEvent, SliderState};
use illuminator_core::volume::Volume;
use std::sync::Arc;
use std::time::Duration;

use super::Viewer;

pub(super) struct FrameSlider {
    pub(super) state: Entity<SliderState>,
    pub(super) last_frame: usize,
    _changes: Subscription,
}

impl Viewer {
    pub(super) fn step_frame(&mut self, delta: isize, window: &mut Window, cx: &mut Context<Self>) {
        self.go_to_frame(self.frame.saturating_add_signed(delta), window, cx);
    }

    pub(super) fn start_playback(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.frame_slider.is_none() {
            return;
        }
        let interval = Duration::from_secs_f64(1.0 / f64::from(self.playback_frames_per_second));
        self.playback_task = Some(cx.spawn_in(window, async move |this, cx| {
            loop {
                let Ok((next, volumes)) =
                    this.update_in(cx, |viewer, window, _| viewer.next_playback_frame(window))
                else {
                    break; // viewer is gone here
                };
                let timer = cx.background_executor().timer(interval);
                let read_ahead = cx.background_spawn(async move {
                    for volume in volumes {
                        if let Err(error) = volume.read_ahead(next) {
                            eprintln!("Illuminator: reading frame {}: {error}", next + 1);
                        }
                    }
                });
                if !wait_until_drawn(&this, cx).await {
                    return; // viewer is gone here
                }
                futures::join!(timer, read_ahead);
                let stepped = this.update_in(cx, |viewer, window, cx| {
                    viewer.go_to_frame(next, window, cx);
                });
                if stepped.is_err() {
                    break;
                }
            }
        }));
    }

    pub(super) fn set_frames_per_second(
        &mut self,
        rate: u32,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.playback_frames_per_second = rate;
        if self.playback_task.is_some() {
            self.start_playback(window, cx);
        }
        cx.notify();
    }

    pub(super) fn select_frame_at(
        &mut self,
        x: Pixels,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(index) = self.selected_layer() else {
            return;
        };
        let bounds = self.time_curve_bounds.get();
        let frames = self.layers[index].display.volume().metadata().timepoints();
        if bounds.size.width <= px(0.0) || frames < 2 {
            return;
        }
        let fraction = ((x - bounds.left()) / bounds.size.width).clamp(0.0, 1.0);
        let frame = (fraction * (frames - 1) as f32).round() as usize;
        self.go_to_frame(frame, window, cx);
    }

    pub(super) fn update_frame_slider(&mut self, cx: &mut Context<Self>) {
        let frames = self
            .layers
            .iter()
            .map(|layer| layer.display.volume().metadata().timepoints())
            .max()
            .unwrap_or(1);
        let last_frame = frames - 1;
        self.frame = self.frame.min(last_frame);
        if last_frame == 0 {
            // no 4d layers left
            self.frame_slider = None;
            self.playback_task = None;
            return;
        }
        if self
            .frame_slider
            .as_ref()
            .is_some_and(|s| s.last_frame == last_frame)
        {
            return;
        }
        let frame = self.frame as f32;
        let state = cx.new(|_| {
            SliderState::new()
                .min(0.0)
                .max(last_frame as f32)
                .step(1.0)
                .default_value(frame)
        });
        let changes = cx.subscribe(&state, |viewer, _, event: &SliderEvent, cx| {
            let SliderEvent::Change(value) = event;
            viewer.set_frame(value.round() as usize, cx);
        });
        self.frame_slider = Some(FrameSlider {
            state,
            last_frame,
            _changes: changes,
        });
    }

    pub(super) fn go_to_frame(
        &mut self,
        frame: usize,
        _window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(slider) = &self.frame_slider else {
            return;
        };
        let frame = frame.min(slider.last_frame);
        if frame != self.frame {
            let state = slider.state.clone();
            state.update(cx, |state, cx| state.set_value(frame as f32, cx));
            self.set_frame(frame, cx);
        }
    }

    /// Goes to the typed frame on enter and gives the keyboard back to the views
    pub(super) fn handle_frame_input(
        &mut self,
        input: &Entity<InputState>,
        event: &InputEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if !matches!(event, InputEvent::PressEnter { .. }) {
            return;
        }
        if let Ok(number) = input.read(cx).value().trim().parse::<usize>() {
            self.playback_task = None; // would move on from the typed frame
            self.go_to_frame(number.saturating_sub(1), window, cx);
        }
        self.focus_handle.focus(window, cx);
        cx.notify();
    }

    fn next_playback_frame(&self, window: &Window) -> (usize, Vec<Arc<Volume>>) {
        let last = self.frame_slider.as_ref().map_or(0, |s| s.last_frame);
        let next = if self.frame >= last {
            0
        } else {
            self.frame + 1
        };
        let mut sagittal_layer_indices: Vec<usize> = self
            .views(window)
            .iter()
            .filter(|view| view.axis == ViewPlane::Sagittal)
            .flat_map(|view| view.layers.clone())
            .collect();
        sagittal_layer_indices.sort_unstable();
        sagittal_layer_indices.dedup();
        let volumes = sagittal_layer_indices
            .into_iter()
            .map(|index| &self.layers[index])
            .filter(|layer| layer.visible && layer.display.volume().metadata().timepoints() > 1)
            .map(|layer| layer.display.shared_volume())
            .collect();
        (next, volumes)
    }

    fn is_frame_drawn(&self, window: &Window) -> bool {
        self.views(window).iter().all(|view| {
            view.layers.iter().all(|&index| {
                let layer = &self.layers[index];
                !layer.visible
                    || layer.panel(view.slot).is_some_and(|panel| {
                        !panel.render_pending
                            && panel.image.as_ref().is_some_and(|image| {
                                image.key.sample_key.frame == layer.display.frame()
                            })
                    })
            })
        })
    }

    fn set_frame(&mut self, frame: usize, cx: &mut Context<Self>) {
        self.frame = frame;
        for index in 0..self.layers.len() {
            if let Err(error) = self.layers[index].display.set_frame(frame) {
                eprintln!("Illuminator: layer {}: {error}", index + 1);
            }
        }
        cx.notify();
    }
}

/// Waits until every visible layer shows the current frame.
/// Returns false if the viewer was closed in the meantime.
async fn wait_until_drawn(viewer: &WeakEntity<Viewer>, cx: &mut AsyncWindowContext) -> bool {
    loop {
        cx.background_executor()
            .timer(Duration::from_millis(5))
            .await;
        match viewer.update_in(cx, |viewer, window, _| viewer.is_frame_drawn(window)) {
            Ok(true) => return true,
            Ok(false) => continue,
            Err(_) => return false,
        }
    }
}
