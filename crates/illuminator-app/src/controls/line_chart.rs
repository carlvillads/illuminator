//! A line through a series of values, with a readout of the value under the pointer.

use gpui::prelude::*;
use gpui::{
    App, Bounds, ElementId, Entity, Hsla, MouseMoveEvent, PathBuilder, Pixels, SharedString,
    Window, canvas, deferred, div, fill, point, px, size,
};
use std::cell::Cell;
use std::rc::Rc;

use crate::theme::ActiveTheme;

type Readout = Rc<dyn Fn(usize, f64) -> SharedString>;

const STROKE_WIDTH: Pixels = px(1.5);
const MARKER_DIAMETER: Pixels = px(6.0);
const READOUT_GAP: Pixels = px(6.0);

/// The value under the pointer and where the chart was last drawn.
#[derive(Default)]
struct ChartHover {
    index: Option<usize>,
    bounds: Rc<Cell<Bounds<Pixels>>>,
}

#[derive(IntoElement)]
pub struct LineChart {
    id: ElementId,
    values: Rc<[f64]>,
    low: f64,
    high: f64,
    padding_top: Pixels,
    stroke: Option<Hsla>,
    readout: Option<Readout>,
}

impl LineChart {
    /// Non-finite values are drawn at the bottom of the domain.
    pub fn new(id: impl Into<ElementId>, values: impl Into<Rc<[f64]>>) -> Self {
        let values = values.into();
        let finite = values.iter().copied().filter(|value| value.is_finite());
        let low = finite.clone().fold(f64::INFINITY, f64::min);
        let high = finite.fold(f64::NEG_INFINITY, f64::max);
        Self {
            id: id.into(),
            values,
            low,
            high,
            padding_top: px(0.0),
            stroke: None,
            readout: None,
        }
    }

    pub fn y_domain(mut self, low: f64, high: f64) -> Self {
        self.low = low;
        self.high = high;
        self
    }

    /// Space kept free above the highest value
    pub fn padding_top(mut self, padding: Pixels) -> Self {
        self.padding_top = padding;
        self
    }

    /// Defaults to the theme's primary color
    pub fn stroke(mut self, color: impl Into<Hsla>) -> Self {
        self.stroke = Some(color.into());
        self
    }

    /// The text shown for the value under the pointer from its index and value.
    pub fn readout(mut self, text: impl Fn(usize, f64) -> SharedString + 'static) -> Self {
        self.readout = Some(Rc::new(text));
        self
    }
}

/// Where value `index` of `count` is drawn as a fraction of the width.
fn horizontal_fraction(index: usize, count: usize) -> f32 {
    if count > 1 {
        index as f32 / (count - 1) as f32
    } else {
        0.5
    }
}

/// The index of the value nearest to horizontal position `x` in `bounds`
fn nearest_index(x: Pixels, bounds: Bounds<Pixels>, count: usize) -> Option<usize> {
    if count == 0 || bounds.size.width <= px(0.0) {
        return None;
    }
    let fraction = ((x - bounds.left()) / bounds.size.width).clamp(0.0, 1.0);
    Some(((fraction * (count - 1) as f32).round() as usize).min(count - 1))
}

/// Position of each value in `bounds`
fn plot_points(
    values: &[f64],
    (low, high): (f64, f64),
    padding_top: Pixels,
    bounds: Bounds<Pixels>,
) -> Vec<gpui::Point<Pixels>> {
    let span = if high > low { high - low } else { 1.0 };
    let usable_height = (bounds.size.height - padding_top).max(px(0.0));
    values
        .iter()
        .enumerate()
        .map(|(index, &value)| {
            let value = if value.is_finite() { value } else { low };
            let fraction = ((value - low) / span).clamp(0.0, 1.0) as f32;
            point(
                bounds.left() + bounds.size.width * horizontal_fraction(index, values.len()),
                bounds.bottom() - usable_height * fraction,
            )
        })
        .collect()
}

impl RenderOnce for LineChart {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let hover = window.use_keyed_state(self.id.clone(), cx, |_, _| ChartHover::default());
        let bounds_cell = Rc::clone(&hover.read(cx).bounds);
        let hovered = hover.read(cx).index;
        let theme = cx.theme();
        let stroke = self.stroke.unwrap_or(theme.primary);
        let (popover, popover_foreground, border) =
            (theme.popover, theme.popover_foreground, theme.border);
        let values = Rc::clone(&self.values);
        let domain = (self.low, self.high);
        let padding_top = self.padding_top;
        let count = values.len();

        let plot = canvas(
            {
                let bounds_cell = Rc::clone(&bounds_cell);
                move |bounds, _, _| bounds_cell.set(bounds)
            },
            move |bounds, _, window, _| {
                let points = plot_points(&values, domain, padding_top, bounds);
                if let Some((first, rest)) = points.split_first() {
                    let mut path = PathBuilder::stroke(STROKE_WIDTH);
                    path.move_to(*first);
                    for point in rest {
                        path.line_to(*point);
                    }
                    if let Ok(path) = path.build() {
                        window.paint_path(path, stroke);
                    }
                }
                if let Some(center) = hovered.and_then(|index| points.get(index)) {
                    let radius = MARKER_DIAMETER / 2.0;
                    let marker = Bounds::new(
                        point(center.x - radius, center.y - radius),
                        size(MARKER_DIAMETER, MARKER_DIAMETER),
                    );
                    window.paint_quad(fill(marker, stroke).corner_radii(radius));
                }
            },
        )
        .absolute()
        .size_full();

        // The readout sits at the top, beside the marker on the side with more room.
        let readout = match (hovered, &self.readout) {
            (Some(index), Some(text)) if index < count => {
                let bounds = bounds_cell.get();
                let x = bounds.size.width * horizontal_fraction(index, count);
                let label = div()
                    .absolute()
                    .top_0()
                    .px_1()
                    .rounded_sm()
                    .border_1()
                    .border_color(border)
                    .bg(popover)
                    .text_color(popover_foreground)
                    .text_xs()
                    .whitespace_nowrap()
                    .child(text(index, self.values[index]));
                let label = if x < bounds.size.width / 2.0 {
                    label.left(x + READOUT_GAP)
                } else {
                    label.right(bounds.size.width - x + READOUT_GAP)
                };
                Some(label)
            }
            _ => None,
        };

        div()
            .id(self.id)
            .relative()
            .size_full()
            .on_mouse_move(update_hover(&hover, count))
            .on_hover({
                let hover = hover.clone();
                move |hovering, _, cx| {
                    if !*hovering {
                        set_hovered(&hover, None, cx);
                    }
                }
            })
            .child(plot)
            // painted last so lines the application draws over the chart do not cross it
            .children(readout.map(deferred))
    }
}

fn update_hover(
    hover: &Entity<ChartHover>,
    count: usize,
) -> impl Fn(&MouseMoveEvent, &mut Window, &mut App) + 'static {
    let hover = hover.clone();
    move |event, _, cx| {
        let bounds = hover.read(cx).bounds.get();
        let index = bounds
            .contains(&event.position)
            .then(|| nearest_index(event.position.x, bounds, count))
            .flatten();
        set_hovered(&hover, index, cx);
    }
}

fn set_hovered(hover: &Entity<ChartHover>, index: Option<usize>, cx: &mut App) {
    hover.update(cx, |hover, cx| {
        if hover.index != index {
            hover.index = index;
            cx.notify();
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    fn bounds() -> Bounds<Pixels> {
        Bounds::new(point(px(10.0), px(20.0)), size(px(100.0), px(50.0)))
    }

    #[test]
    fn values_span_the_width_and_the_domain_spans_the_height_below_the_padding() {
        let points = plot_points(&[0.0, 5.0, 10.0], (0.0, 10.0), px(10.0), bounds());
        assert_eq!(points[0], point(px(10.0), px(70.0)));
        assert_eq!(points[1], point(px(60.0), px(50.0)));
        assert_eq!(points[2], point(px(110.0), px(30.0)));
    }

    #[test]
    fn non_finite_values_sit_at_the_bottom() {
        let points = plot_points(&[f64::NAN, 10.0], (0.0, 10.0), px(0.0), bounds());
        assert_eq!(points[0].y, px(70.0));
    }

    #[test]
    fn the_pointer_selects_the_nearest_value() {
        assert_eq!(nearest_index(px(10.0), bounds(), 5), Some(0));
        assert_eq!(nearest_index(px(36.0), bounds(), 5), Some(1));
        assert_eq!(nearest_index(px(200.0), bounds(), 5), Some(4));
        assert_eq!(nearest_index(px(50.0), bounds(), 0), None);
    }
}
