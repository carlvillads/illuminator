//! Horizontal slider over a (numeric) range.

use gpui::prelude::*;
use gpui::{
    App, Bounds, Context, DragMoveEvent, Empty, Entity, EventEmitter, MouseButton, Pixels,
    SharedString, Window, canvas, div, px, relative,
};

use crate::theme::ActiveTheme;

const THUMB_SIZE: f32 = 12.0;
const HIT_HEIGHT: f32 = 20.0;

pub enum SliderEvent {
    Change(f32),
}

pub struct SliderState {
    min: f32,
    max: f32,
    step: f32,
    value: f32,
    track: Bounds<Pixels>, // where slider was last drawn. used for pointer position measurements.
}

impl EventEmitter<SliderEvent> for SliderState {}

impl Default for SliderState {
    fn default() -> Self {
        Self::new()
    }
}

impl SliderState {
    pub fn new() -> Self {
        Self {
            min: 0.0,
            max: 100.0,
            step: 1.0,
            value: 0.0,
            track: Bounds::default(),
        }
    }

    pub fn min(mut self, min: f32) -> Self {
        self.min = min;
        self
    }

    pub fn max(mut self, max: f32) -> Self {
        self.max = max;
        self
    }

    pub fn step(mut self, step: f32) -> Self {
        self.step = step;
        self
    }

    pub fn default_value(mut self, value: f32) -> Self {
        self.value = self.constrain(value);
        self
    }

    /// Move slider without emitting [`SliderEvent::Change`]
    pub fn set_value(&mut self, value: f32, cx: &mut Context<Self>) {
        self.value = self.constrain(value);
        cx.notify();
    }

    fn constrain(&self, value: f32) -> f32 {
        let stepped = if self.step > 0.0 {
            self.min + ((value - self.min) / self.step).round() * self.step
        } else {
            value
        };
        stepped.clamp(self.min, self.max.max(self.min))
    }

    fn fraction(&self) -> f32 {
        let span = self.max - self.min;
        if span > 0.0 {
            (self.value - self.min) / span
        } else {
            0.0
        }
    }

    fn move_to_pointer(&mut self, x: Pixels, cx: &mut Context<Self>) {
        let width = f32::from(self.track.size.width);
        if width <= 0.0 {
            return;
        }
        let fraction = (f32::from(x - self.track.left()) / width).clamp(0.0, 1.0);
        let value = self.constrain(self.min + fraction * (self.max - self.min));
        if value != self.value {
            self.value = value;
            cx.emit(SliderEvent::Change(value));
            cx.notify();
        }
    }
}

/// Payload of thumb drag
struct SliderDrag;

// nothing follows the pointer while thumb is dragged
struct InvisibleDragPreview;

impl Render for InvisibleDragPreview {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        Empty
    }
}

#[derive(IntoElement)]
pub struct Slider {
    state: Entity<SliderState>,
    label: Option<SharedString>,
}

impl Slider {
    pub fn new(state: &Entity<SliderState>) -> Self {
        Self {
            state: state.clone(),
            label: None,
        }
    }

    pub fn label(mut self, text: impl Into<SharedString>) -> Self {
        self.label = Some(text.into());
        self
    }
}

impl RenderOnce for Slider {
    fn render(self, _: &mut Window, cx: &mut App) -> impl IntoElement {
        let theme = cx.theme();
        let (bar, thumb) = (theme.slider_bar, theme.slider_thumb);
        let fraction = self.state.read(cx).fraction();
        let (measure, press, drag) = (self.state.clone(), self.state.clone(), self.state.clone());
        div()
            .id(gpui::ElementId::View(self.state.entity_id()))
            .relative()
            .w_full()
            .child(
                canvas(
                    move |bounds, _, cx| measure.update(cx, |state, _| state.track = bounds),
                    |_, _, _, _| {},
                )
                .absolute()
                .size_full(),
            )
            .map(|slider| match self.label {
                Some(label) => slider
                    .h_5()
                    .rounded(theme.radius)
                    .overflow_hidden()
                    .bg(theme.secondary)
                    .child(div().h_full().bg(bar.opacity(0.4)).w(relative(fraction)))
                    .child(
                        div()
                            .absolute()
                            .inset_0()
                            .flex()
                            .items_center()
                            .justify_center()
                            .text_xs()
                            .text_color(theme.button_foreground)
                            .child(label),
                    ),
                None => slider
                    .h(px(HIT_HEIGHT))
                    .flex()
                    .items_center()
                    .child(
                        div()
                            .w_full()
                            .h_1()
                            .rounded_full()
                            .bg(bar.opacity(0.25))
                            .child(div().h_full().rounded_full().bg(bar).w(relative(fraction))),
                    )
                    .child(
                        div()
                            .absolute()
                            .top(px((HIT_HEIGHT - THUMB_SIZE) / 2.0))
                            .left(relative(fraction))
                            .ml(px(-THUMB_SIZE / 2.0))
                            .size(px(THUMB_SIZE))
                            .rounded_full()
                            .border_1()
                            .border_color(bar)
                            .bg(thumb),
                    ),
            })
            .on_mouse_down(MouseButton::Left, move |event, _, cx| {
                press.update(cx, |state, cx| state.move_to_pointer(event.position.x, cx));
            })
            .on_drag(SliderDrag, |_, _, _, cx| cx.new(|_| InvisibleDragPreview))
            .on_drag_move(move |event: &DragMoveEvent<SliderDrag>, _, cx| {
                drag.update(cx, |state, cx| {
                    state.move_to_pointer(event.event.position.x, cx)
                });
            })
    }
}
