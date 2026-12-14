//! Settings of the selected layer.

use gpui::prelude::FluentBuilder;
use gpui::{
    AnyElement, App, AppContext, Bounds, Canvas, Context, Div, DragMoveEvent, Entity, Focusable,
    Hsla, InteractiveElement, IntoElement, MouseButton, MouseDownEvent, MouseMoveEvent,
    ParentElement, Pixels, SharedString, StatefulInteractiveElement, Styled, Subscription, Window,
    canvas, div, fill, point, px, relative,
};
use illuminator_core::colormap::Colormap;
use illuminator_core::display::VolumeDisplay;
use illuminator_core::histogram::Histogram;
use illuminator_core::slicer::Coloring;
use std::rc::Rc;

use crate::assets::ApplicationUiIcon;
use crate::controls::{
    Button, Checkbox, Input, InputEvent, InputState, LineChart, PopupMenuItem, Slider, Tooltip,
    h_flex, v_flex,
};
use crate::settings::Settings;
use crate::shortcuts::{
    self, FitWindow, NextColormap, ShowHistogramWindow, ShowTimeSeriesWindow, window_preset_keys,
};
use crate::theme::ActiveTheme;
use crate::ui::{
    self, colormap_strip, format_editable_value, format_value, parse_value, rgb_to_rgba,
    section_title,
};

use super::{
    CORNER_TEXT_FONT_SIZE, STALE_OPACITY, SynchronizationMode, Viewer, WindowEdge, WindowEdgeDrag,
    WindowPreset,
};

const HISTOGRAM_HEIGHT: f32 = 56.0;
const TIME_CURVE_HEIGHT: f32 = 64.0;
const TRANSFER_STRIP_HEIGHT: f32 = 6.0;
const WINDOW_PRESETS: &[WindowPresetGroup] = &[
    WindowPresetGroup {
        title: "CT (HU)",
        presets: &[
            ("Brain  W 80 L 40", WindowPreset::Limits(0.0, 80.0)),
            ("Subdural  W 200 L 75", WindowPreset::Limits(-25.0, 175.0)),
            ("Stroke  W 40 L 40", WindowPreset::Limits(20.0, 60.0)),
            (
                "Soft tissue  W 400 L 50",
                WindowPreset::Limits(-150.0, 250.0),
            ),
            ("Lung  W 1500 L -600", WindowPreset::Limits(-1350.0, 150.0)),
            ("Bone  W 1800 L 400", WindowPreset::Limits(-500.0, 1300.0)),
        ],
    },
    WindowPresetGroup {
        title: "PET (SUV)",
        presets: &[
            ("0 to 5", WindowPreset::Limits(0.0, 5.0)),
            ("0 to 10", WindowPreset::Limits(0.0, 10.0)),
        ],
    },
    WindowPresetGroup {
        title: "Histogram",
        presets: &[
            ("Full range", WindowPreset::Percentiles(0.0, 1.0)),
            ("1 to 99 %", WindowPreset::Percentiles(0.01, 0.99)),
            ("5 to 95 %", WindowPreset::Percentiles(0.05, 0.95)),
        ],
    },
];

impl Viewer {
    /// Settings of the selected layer
    pub(super) fn render_layer_settings(&self, cx: &mut Context<Self>) -> AnyElement {
        let Some(index) = self.selected_layer() else {
            return div().into_any_element();
        };
        let theme = cx.theme();
        let (muted, danger) = (theme.muted_foreground, theme.danger);
        let layer = &self.layers[index];
        let display = &layer.display;
        let anatomical = display.geometry().anatomical;
        let overlaid = self.layout.is_overlaid();
        let lowest_visible_layer = self.layers.iter().position(|layer| layer.visible);
        let show_world_link = !overlaid
            && self.cursor_synchronization
            && self.sync_mode == SynchronizationMode::World
            && anatomical;

        ui::panel(format!("Layer {}", index + 1), cx)
            .when(
                overlaid && lowest_visible_layer != Some(index),
                |settings| {
                    settings.child(
                        ui::setting_row("Opacity", muted)
                            .child(div().flex_1().child(Slider::new(&layer.opacity_slider)))
                            .child(
                                div()
                                    .w(px(32.0))
                                    .text_xs()
                                    .child(format!("{:.0}%", layer.opacity * 100.0)),
                            ),
                    )
                },
            )
            .child(if display.label_mode() {
                self.render_label_settings(index, cx)
            } else {
                self.render_intensity_settings(index, cx)
            })
            .children(self.render_time_curve(index, cx))
            .child(display_checkbox(
                index,
                "labels",
                "Label map",
                display.label_mode(),
                VolumeDisplay::set_label_mode,
                cx,
            ))
            .when(display.has_anatomical_transform(), |settings| {
                settings.child(display_checkbox(
                    index,
                    "native",
                    "Native axes",
                    display.options().native,
                    VolumeDisplay::set_native,
                    cx,
                ))
            })
            .when(display.units_unknown(), |settings| {
                settings.child(display_checkbox(
                    index,
                    "assume-millimeters",
                    "Assume mm",
                    display.options().assume_millimeters,
                    VolumeDisplay::set_assume_millimeters,
                    cx,
                ))
            })
            .when(show_world_link, |settings| {
                settings.child(display_checkbox(
                    index,
                    "link",
                    "Link in world",
                    display.world_link_enabled,
                    |display, link| {
                        display.world_link_enabled = link;
                        Ok(())
                    },
                    cx,
                ))
            })
            .when(overlaid && !anatomical, |settings| {
                settings.child(
                    div()
                        .text_xs()
                        .text_color(danger)
                        .child("Shown on voxel axes. Overlay position may be wrong"),
                )
            })
            .into_any_element()
    }

    /// Settings of a layer shown as a label map
    fn render_label_settings(&self, index: usize, cx: &mut Context<Self>) -> Div {
        let muted = cx.theme().muted_foreground;
        let display = &self.layers[index].display;
        let id = |name: &'static str| (name, index as u64);
        v_flex()
            .gap_1p5()
            .child(
                ui::setting_row("Labels", muted)
                    .child(
                        div()
                            .flex_1()
                            .child(format!("{} labels", display.label_count())),
                    )
                    .child(
                        Button::new(id("statistics"))
                            .xsmall()
                            .label("Statistics\u{2026}")
                            .on_click(cx.listener(move |viewer, _, window, cx| {
                                viewer.show_statistics(index, window, cx);
                            })),
                    ),
            )
            .child(
                Checkbox::new(id("outline"))
                    .label("Outline")
                    .checked(display.outline)
                    .on_click(cx.listener(move |viewer, checked: &bool, _, cx| {
                        viewer.layers[index].display.outline = *checked;
                        cx.notify();
                    })),
            )
    }

    /// Settings of a layer shown with a colormap
    fn render_intensity_settings(&self, index: usize, cx: &mut Context<Self>) -> Div {
        let muted = cx.theme().muted_foreground;
        let layer = &self.layers[index];
        let display = &layer.display;
        let id = |name: &'static str| (name, index as u64);
        let limit = |input: &Entity<InputState>| div().flex_1().child(Input::new(input).xsmall());
        v_flex()
            .gap_1p5()
            .child(
                ui::setting_row("Window", muted)
                    .child(div().flex_1())
                    .child(self.window_presets_button(index, cx))
                    .child(
                        Button::new(id("auto"))
                            .ghost()
                            .xsmall()
                            .icon(ApplicationUiIcon::FitWindow)
                            .tooltip_with_action(
                                "Fit to the current frame",
                                &FitWindow,
                                Some(shortcuts::VIEWER_CONTEXT),
                            )
                            .on_click(cx.listener(move |viewer, _, _, cx| {
                                viewer.fit_window(index, cx);
                            })),
                    )
                    .child(
                        Button::new(id("histogram-window"))
                            .ghost()
                            .xsmall()
                            .icon(ApplicationUiIcon::Expand)
                            .tooltip_with_action(
                                "Histogram window",
                                &ShowHistogramWindow,
                                Some(shortcuts::VIEWER_CONTEXT),
                            )
                            .on_click(cx.listener(|viewer, _, window, cx| {
                                viewer.show_histogram(&ShowHistogramWindow, window, cx);
                            })),
                    ),
            )
            .child(
                h_flex()
                    .gap_1()
                    .child(limit(&self.limit_inputs.low))
                    .child(div().text_xs().text_color(muted).child("\u{2013}"))
                    .child(limit(&self.limit_inputs.high)),
            )
            .child(self.render_histogram(index, cx))
            .child(self.render_colormaps(index, cx))
            .child(
                Checkbox::new(id("transparent-below-window"))
                    .label("Transparent below window")
                    .checked(display.transparent_below_window)
                    .on_click(cx.listener(move |viewer, checked: &bool, _, cx| {
                        viewer.layers[index].display.transparent_below_window = *checked;
                        cx.notify();
                    })),
            )
            .child(
                h_flex()
                    .gap_2()
                    .child(
                        Checkbox::new(id("suv"))
                            .label(
                                layer
                                    .suv
                                    .map_or("SUV", |suv| suv.inputs.normalization.suv_name()),
                            )
                            .checked(display.scale() != 1.0)
                            .disabled(layer.suv.is_none())
                            .on_click(cx.listener(move |viewer, checked: &bool, _, cx| {
                                viewer.set_suv_enabled(index, *checked, cx);
                            })),
                    )
                    .child(
                        div()
                            .flex_1()
                            .text_xs()
                            .text_color(muted)
                            .child(layer.suv.map_or("no sidecar", |suv| suv.source)),
                    )
                    .child(
                        Button::new(id("suv-edit"))
                            .ghost()
                            .xsmall()
                            .label("Edit\u{2026}")
                            .tooltip("Edit SUV calculation")
                            .on_click(cx.listener(move |viewer, _, window, cx| {
                                viewer.open_suv_form(index, window, cx);
                            })),
                    ),
            )
            .when(display.range().is_none(), |settings| {
                settings.child(
                    div()
                        .text_xs()
                        .text_color(muted)
                        .child("No finite values in this frame"),
                )
            })
    }

    /// Shows the selected layers window limits in text fields.
    pub(super) fn refresh_window_limit_inputs(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(index) = self.selected_layer() else {
            return;
        };
        let layer = &self.layers[index];
        let (low, high) = layer.display.window_limits();
        self.limit_inputs.load_id = Some(layer.load_id);
        for (input, limit) in [
            (&self.limit_inputs.low, low),
            (&self.limit_inputs.high, high),
        ] {
            let text = format_editable_value(limit);
            let state = input.read(cx);
            if !state.focus_handle(cx).is_focused(window) && state.value().as_ref() != text {
                input.update(cx, |state, cx| state.set_value(text, window, cx));
            }
        }
    }

    /// Applies the typed limits and gives the keyboard back to the views.
    /// Works by leaving the field or hitting enter.
    fn handle_window_limit_input(
        &mut self,
        _: &Entity<InputState>,
        event: &InputEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        match event {
            InputEvent::PressEnter { .. } => {
                self.apply_typed_limits(cx);
                self.focus_handle.focus(window, cx);
            }
            InputEvent::Blur => self.apply_typed_limits(cx),
            _ => {}
        }
    }

    /// Sets the window to the limits in the text fields.
    fn apply_typed_limits(&mut self, cx: &mut Context<Self>) {
        let Some(load_id) = self.limit_inputs.load_id else {
            return;
        };
        let low_text = self.limit_inputs.low.read(cx).value();
        let high_text = self.limit_inputs.high.read(cx).value();
        let Some(layer) = self.layer_by_id(load_id) else {
            return;
        };
        let (low, high) = layer.display.window_limits();
        // a field that still shows its limit keeps the exact value, not the rounded text
        let parsed_limit = |text: &str, limit: f64| {
            if text == format_editable_value(limit) {
                Some(limit)
            } else {
                parse_value(text)
            }
        };
        if let (Some(low), Some(high)) =
            (parsed_limit(&low_text, low), parsed_limit(&high_text, high))
        {
            layer.display.set_window_limits(low, high);
        }
        cx.notify();
    }

    /// The current colormap. The menu lists all colormaps.
    fn render_colormaps(&self, index: usize, cx: &mut Context<Self>) -> Div {
        let muted = cx.theme().muted_foreground;
        let current = self.layers[index].display.colormap;
        let viewer = cx.entity().downgrade();
        ui::setting_row("Colormap", muted).child(
            h_flex()
                .flex_1()
                .gap_1()
                .child(
                    Button::new(("colormap-next", index))
                        .outline()
                        .xsmall()
                        .flex_1()
                        .child(colormap_preview(current).flex_1())
                        .tooltip_with_action(
                            "Next colormap",
                            &NextColormap,
                            Some(shortcuts::VIEWER_CONTEXT),
                        )
                        .on_click(cx.listener(move |viewer, _, _, cx| {
                            let display = &mut viewer.layers[index].display;
                            display.colormap = display.colormap.next();
                            cx.notify();
                        })),
                )
                .child(
                    Button::new(("colormap-menu", index))
                        .outline()
                        .xsmall()
                        .dropdown_caret(true)
                        .dropdown_menu(move |mut menu, _, _| {
                            for colormap in Colormap::ALL {
                                let viewer = viewer.clone();
                                let item = PopupMenuItem::element(move |_, _| {
                                    colormap_preview(colormap)
                                        .id(colormap.id())
                                        .flex_1()
                                        .tooltip(Tooltip::text(colormap.description()))
                                })
                                .checked(colormap == current)
                                .on_click(move |_, _, cx| {
                                    let _ = viewer.update(cx, |viewer, cx| {
                                        viewer.layers[index].display.colormap = colormap;
                                        cx.notify();
                                    });
                                });
                                menu = menu.item(item);
                            }
                            menu
                        }),
                ),
        )
    }

    fn render_histogram(&self, index: usize, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = cx.theme();
        let (muted, foreground, info, background, border) = (
            theme.muted_foreground,
            theme.foreground,
            theme.info,
            theme.secondary,
            theme.border,
        );
        let layer = &self.layers[index];
        let load_id = layer.load_id;
        let chart = div()
            .id(("histogram", index))
            .relative()
            .w_full()
            .h(px(HISTOGRAM_HEIGHT))
            .rounded_sm()
            .overflow_hidden()
            .bg(background)
            .on_drag_move(cx.listener(
                move |viewer, event: &DragMoveEvent<WindowEdgeDrag>, _, cx| {
                    let drag = *event.drag(cx);
                    if drag.load_id == load_id {
                        viewer.drag_window_edge(drag, event.event.position, event.bounds, cx);
                    }
                },
            ));
        let counting_message: SharedString = if self.playback_task.is_some() {
            "Counting paused during playback".into()
        } else {
            "Counting values\u{2026}".into()
        };
        let Some(histogram) = layer.shown_histogram() else {
            let message = if layer.histogram.key == Some(layer.histogram_key()) {
                match &layer.histogram.error {
                    Some(error) => format!("Cannot count values: {error}").into(),
                    None => "No values to count".into(),
                }
            } else {
                counting_message
            };
            return v_flex()
                .gap_0p5()
                .child(
                    chart
                        .flex()
                        .items_center()
                        .justify_center()
                        .px_2()
                        .text_center()
                        .text_xs()
                        .text_color(muted)
                        .child(message),
                )
                .child(div().h(px(TRANSFER_STRIP_HEIGHT)))
                .child(histogram_range_labels("0", "0", muted).invisible()); // holds the height while counting
        };

        let stale = layer.current_histogram().is_none();
        let opacity = if stale { STALE_OPACITY } else { 1.0 };
        let span = histogram.maximum - histogram.minimum;
        let position_of = |value: f64| {
            if span > 0.0 {
                ((value - histogram.minimum) / span) as f32
            } else {
                0.5
            }
        };
        let (low, high) = layer.display.window_limits();
        let peak = histogram.counts.iter().copied().max().unwrap_or(0).max(1);
        let bars = histogram
            .counts
            .iter()
            .enumerate()
            .filter(|&(_, &count)| count > 0)
            .map(|(bin, &count)| {
                let center = histogram.minimum + (bin as f64 + 0.5) * histogram.bin_width();
                let inside = (low..=high).contains(&center);
                SidebarColumn {
                    index: bin,
                    height: ((count as f64).ln_1p() / (peak as f64).ln_1p()) as f32,
                    color: if inside {
                        foreground.opacity(opacity)
                    } else {
                        muted.opacity(0.5 * opacity)
                    },
                }
            })
            .collect();
        let bars = column_canvas(bars, histogram.counts.len());
        let window_edge_handle = |window_edge_handle: WindowEdge, value: f64| {
            let id = match window_edge_handle {
                WindowEdge::Low => "window-low",
                WindowEdge::High => "window-high",
            };
            div()
                .id((id, index))
                .absolute()
                .top_0()
                .bottom_0()
                .left(relative(position_of(value).clamp(0.0, 1.0)))
                .ml(px(-4.0))
                .w(px(8.0))
                .flex()
                .justify_center()
                .cursor_ew_resize()
                .child(div().w(px(2.0)).h_full().bg(info))
                .on_drag(
                    WindowEdgeDrag {
                        load_id,
                        edge: window_edge_handle,
                    },
                    |drag, _, _, cx| cx.new(|_| *drag),
                )
        };
        let shaded_left = position_of(low).clamp(0.0, 1.0);
        let shaded_right = position_of(high).clamp(0.0, 1.0);

        v_flex()
            .gap_0p5()
            .child(
                chart
                    .child(bars.absolute().size_full())
                    .child(
                        div()
                            .absolute()
                            .top_0()
                            .bottom_0()
                            .left(relative(shaded_left))
                            .w(relative(shaded_right - shaded_left))
                            .bg(info.opacity(0.15)),
                    )
                    .when(stale, |chart| {
                        chart.child(
                            div()
                                .absolute()
                                .top_1()
                                .right_1()
                                .px_1()
                                .rounded_sm()
                                .border_1()
                                .border_color(border)
                                .bg(background)
                                .text_size(px(CORNER_TEXT_FONT_SIZE))
                                .text_color(muted)
                                .child(counting_message),
                        )
                    })
                    .child(window_edge_handle(WindowEdge::Low, low))
                    .child(window_edge_handle(WindowEdge::High, high)),
            )
            .child(transfer_strip(histogram, layer.display.coloring(), opacity))
            .child(histogram_range_labels(
                format_value(histogram.minimum),
                format_value(histogram.maximum),
                muted.opacity(opacity),
            ))
    }

    fn render_time_curve(&self, index: usize, cx: &mut Context<Self>) -> Option<AnyElement> {
        let layer = &self.layers[index];
        let frames = layer.display.volume().metadata().timepoints();
        if frames < 2 {
            return None;
        }
        let theme = cx.theme();
        let (muted, info, background, stroke) = (
            theme.muted_foreground,
            theme.info,
            theme.secondary,
            theme.foreground,
        );
        let title = section_title("Curve at cursor", cx).child(
            Button::new(("time-series-window", index))
                .ghost()
                .xsmall()
                .icon(ApplicationUiIcon::Expand)
                .tooltip_with_action(
                    "Time series window",
                    &ShowTimeSeriesWindow,
                    Some(shortcuts::VIEWER_CONTEXT),
                )
                .on_click(cx.listener(|viewer, _, window, cx| {
                    viewer.show_time_series(&ShowTimeSeriesWindow, window, cx);
                })),
        );
        let Some(curve) = &layer.time_curve else {
            let message = if layer.time_curve_pending {
                "Reading the curve\u{2026}"
            } else {
                "Cursor is outside the volume"
            };
            return Some(
                v_flex()
                    .gap_1()
                    .child(title)
                    .child(
                        div()
                            .w_full()
                            .h(px(TIME_CURVE_HEIGHT))
                            .rounded_sm()
                            .bg(background)
                            .flex()
                            .items_center()
                            .justify_center()
                            .text_xs()
                            .text_color(muted)
                            .child(message),
                    )
                    .child(time_curve_footer("0", "0", muted).invisible())
                    .into_any_element(),
            );
        };

        let finite = curve
            .values
            .iter()
            .copied()
            .filter(|value| value.is_finite());
        let low = finite.clone().fold(0.0, f64::min);
        let high = finite.fold(low, f64::max);
        let high = if high > low { high } else { low + 1.0 };
        let values: Rc<[f64]> = curve
            .values
            .iter()
            .map(|&value| if value.is_finite() { value } else { low })
            .collect();
        let frame = layer.display.frame();
        let value = values.get(frame).copied().unwrap_or(0.0);
        let bounds = Rc::clone(&self.time_curve_bounds);
        let chart = LineChart::new(("time-curve-line", index), values)
            .y_domain(low, high)
            .padding_top(px(4.0))
            .stroke(stroke)
            .readout(|frame, value| format!("Frame {}: {}", frame + 1, format_value(value)).into());
        let plot = div()
            .id(("time-curve", index))
            .relative()
            .w_full()
            .h(px(TIME_CURVE_HEIGHT))
            .rounded_sm()
            .bg(background)
            .cursor_pointer()
            .child(
                canvas(move |area, _, _| bounds.set(area), |_, _, _, _| {})
                    .absolute()
                    .size_full(),
            )
            .child(chart)
            .child(
                div()
                    .absolute()
                    .top_0()
                    .bottom_0()
                    .left(relative(frame as f32 / (frames - 1) as f32))
                    .w(px(1.0))
                    .bg(info),
            )
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|viewer, event: &MouseDownEvent, window, cx| {
                    viewer.select_frame_at(event.position.x, window, cx);
                }),
            )
            .on_mouse_move(cx.listener(|viewer, event: &MouseMoveEvent, window, cx| {
                if event.pressed_button == Some(MouseButton::Left) {
                    viewer.select_frame_at(event.position.x, window, cx);
                }
            }));
        Some(
            v_flex()
                .gap_1()
                .child(title)
                .child(plot)
                .child(time_curve_footer(
                    format!("{} \u{2013} {}", format_value(low), format_value(high)),
                    format!("frame {}: {}", frame + 1, format_value(value)),
                    muted,
                ))
                .into_any_element(),
        )
    }

    /// Menu of window presets for the layer currently at index.
    fn window_presets_button(&self, index: usize, cx: &mut Context<Self>) -> impl IntoElement {
        let viewer = cx.entity().downgrade();
        let load_id = self.layers[index].load_id;
        Button::new(("presets", index))
            .ghost()
            .xsmall()
            .icon(ApplicationUiIcon::WindowPreset)
            .tooltip("Window presets")
            .dropdown_menu(move |mut menu, _, cx| {
                let custom: Vec<_> = cx
                    .global::<Settings>()
                    .window_presets
                    .iter()
                    .enumerate()
                    .map(|(index, preset)| {
                        let keys = window_preset_keys(index).unwrap_or_default();
                        let label = format!("{} {keys}", preset.name);
                        (label, WindowPreset::Limits(preset.low, preset.high))
                    })
                    .collect();
                if !custom.is_empty() {
                    menu = ui::add_choice_items(
                        menu.label("Custom"),
                        &viewer,
                        custom,
                        move |viewer, preset, _, cx| {
                            viewer.apply_window_preset(load_id, preset, cx)
                        },
                    )
                    .separator();
                }

                for (n, group) in WINDOW_PRESETS.iter().enumerate() {
                    if n > 0 {
                        menu = menu.separator();
                    }
                    let choices = group.presets.iter().copied();
                    menu = ui::add_choice_items(
                        menu.label(group.title),
                        &viewer,
                        choices,
                        move |viewer, preset, _, cx| {
                            viewer.apply_window_preset(load_id, preset, cx);
                        },
                    );
                }
                menu
            })
    }
}

/// Text fields for the low and high limit of the window of the selected layer.
pub(super) struct WindowLimitInputs {
    low: Entity<InputState>,
    high: Entity<InputState>,
    /// The layer whose limits the fields show
    load_id: Option<u64>,
    _events: [Subscription; 2],
}

impl WindowLimitInputs {
    pub(super) fn new(window: &mut Window, cx: &mut Context<Viewer>) -> Self {
        let low = cx.new(|cx| InputState::new(window, cx));
        let high = cx.new(|cx| InputState::new(window, cx));
        let events = [&low, &high]
            .map(|input| cx.subscribe_in(input, window, Viewer::handle_window_limit_input));
        Self {
            low,
            high,
            load_id: None,
            _events: events,
        }
    }
}

/// Checkbox that changes a display setting of the layer at `index`.
fn display_checkbox(
    index: usize,
    id: &'static str,
    label: &'static str,
    checked: bool,
    apply_setting: fn(&mut VolumeDisplay, bool) -> illuminator_core::Result<()>,
    cx: &mut Context<Viewer>,
) -> Checkbox {
    Checkbox::new((id, index as u64))
        .label(label)
        .checked(checked)
        .on_click(cx.listener(move |viewer, checked: &bool, _, cx| {
            let checked = *checked;
            viewer.modify_display(index, |display| apply_setting(display, checked), cx);
        }))
}

/// Lowest and highest values under a histogram.
fn histogram_range_labels(
    low: impl Into<SharedString>,
    high: impl Into<SharedString>,
    color: Hsla,
) -> Div {
    h_flex()
        .justify_between()
        .text_size(px(CORNER_TEXT_FONT_SIZE))
        .text_color(color)
        .child(low.into())
        .child(high.into())
}

/// The value range of a time curve and the value at the shown frame.
fn time_curve_footer(
    range: impl Into<SharedString>,
    at_frame: impl Into<SharedString>,
    color: Hsla,
) -> Div {
    h_flex()
        .justify_between()
        .text_xs()
        .text_color(color)
        .child(range.into())
        .child(at_frame.into())
}

/// The colors along the histogram's value axis, as the views show them
fn transfer_strip(histogram: &Histogram, coloring: Coloring, opacity: f32) -> Canvas<()> {
    const BLOCKS: usize = 64;
    let mut blocks = Vec::new();
    if let Coloring::Intensity { colormap, .. } = coloring {
        for block in 0..BLOCKS {
            let fraction = (block as f64 + 0.5) / BLOCKS as f64;
            let value = histogram.minimum + fraction * (histogram.maximum - histogram.minimum);
            if let Some(t) = coloring.window_position(value) {
                let color = Hsla::from(rgb_to_rgba(colormap.color(t)));
                blocks.push(SidebarColumn {
                    index: block,
                    height: 1.0,
                    color: color.opacity(opacity),
                });
            }
        }
    }
    column_canvas(blocks, BLOCKS)
        .w_full()
        .h(px(TRANSFER_STRIP_HEIGHT))
}

fn column_canvas(columns: Vec<SidebarColumn>, column_count: usize) -> Canvas<()> {
    canvas(
        |_, _, _| {},
        move |bounds: Bounds<Pixels>, _, window: &mut Window, _: &mut App| {
            let edge = |index: usize| {
                bounds.left() + bounds.size.width * (index as f32 / column_count as f32)
            };
            for column in &columns {
                let top = bounds.bottom() - bounds.size.height * column.height;
                let area = Bounds::from_corners(
                    point(edge(column.index), top),
                    point(edge(column.index + 1), bounds.bottom()),
                );
                window.paint_quad(fill(area, column.color));
            }
        },
    )
}

/// A color strip and the name of `colormap`.
fn colormap_preview(colormap: Colormap) -> Div {
    h_flex()
        .gap_2()
        .text_xs()
        .child(div().w(px(48.0)).child(colormap_strip(colormap, false, 12)))
        .child(colormap.name())
}

/// Window presets under one heading in the presets menu
struct WindowPresetGroup {
    title: &'static str,
    presets: &'static [(&'static str, WindowPreset)],
}

/// One column of the sidebar histogram or transfer strip
struct SidebarColumn {
    /// Place among the columns from left to right
    index: usize,
    /// Height as a fraction of the canvas from the bottom
    height: f32,
    color: Hsla,
}

#[cfg(test)]
mod tests {
    use super::{WINDOW_PRESETS, WindowPreset};

    #[test]
    fn presets_go_from_low_to_high() {
        for group in WINDOW_PRESETS {
            for (name, preset) in group.presets {
                match *preset {
                    WindowPreset::Limits(low, high) => assert!(low < high, "{name}"),
                    WindowPreset::Percentiles(low, high) => {
                        assert!((0.0..high).contains(&low) && high <= 1.0, "{name}");
                    }
                }
            }
        }
    }
}
