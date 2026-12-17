//! Loading list, layer list, view settings.

use gpui::prelude::FluentBuilder;
use gpui::{
    Anchor, AppContext, Context, Div, FontWeight, Hsla, InteractiveElement, IntoElement,
    ParentElement, Render, Role, SharedString, StatefulInteractiveElement, Styled, Window, div, px,
    relative, svg,
};
use illuminator_core::display::VolumeDisplay;
use illuminator_core::geometry::GeometryOptions;
use illuminator_core::metadata::strip_extension;
use std::path::Path;

use crate::assets::ApplicationUiIcon;
use crate::controls::{Button, HoverCard, IconPath, Input, Slider, h_flex, progress_bar, v_flex};
use crate::shortcuts::{self, CloseLayer, ReloadLayer, ToggleLayerVisibility, TogglePlayback};
use crate::theme::ActiveTheme;
use crate::ui::{self, StyleExtensions, colormap_strip, format_position, format_value};

use super::{Layout, SIDEBAR_WIDTH, SynchronizationMode, Viewer};

/// Label based on file manager
const REVEAL_LABEL: &str = if cfg!(target_os = "macos") {
    "Show in Finder"
} else if cfg!(windows) {
    "Show in Explorer"
} else {
    "Show in File Manager"
};
const PLAYBACK_FRAME_RATES: [u32; 5] = [1, 2, 5, 10, 20];
const LIGHTBOX_GRIDS: [(usize, usize); 6] = [(3, 2), (3, 3), (4, 3), (4, 4), (5, 4), (6, 5)];
const LIGHTBOX_STEPS: [usize; 6] = [1, 2, 3, 4, 5, 10];
const MAXIMUM_FRAME_TICKS: usize = 50;

impl Viewer {
    pub(super) fn render_sidebar(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = cx.theme();
        let (sidebar, panel, radius) = (theme.sidebar, theme.background, theme.radius);
        // one rounded panel inside a strip of the window color
        div()
            .w(px(SIDEBAR_WIDTH))
            .h_full()
            .flex_none()
            .p_1()
            .bg(sidebar)
            .child(
                v_flex()
                    .size_full()
                    .rounded(radius)
                    .bg(panel)
                    .text_sm()
                    .child(
                        v_flex()
                            .id("sidebar")
                            .flex_1()
                            .min_h_0()
                            .overflow_y_scroll()
                            .when(!self.loader.statuses().is_empty(), |sidebar| {
                                sidebar.child(self.render_load_list(cx))
                            })
                            .child(self.render_layer_list(cx))
                            .child(self.render_layer_settings(cx))
                            .children(self.render_time_settings(cx))
                            .child(self.render_view_settings(cx)),
                    )
                    // below the scrolling part, so it is always visible
                    .children(self.render_crosshair(cx)),
            )
    }

    /// A part of the sidebar under a title bar.
    /// Foldable with a mouse click
    pub(super) fn section(
        &self,
        id: &'static str,
        title: impl Into<SharedString>,
        content: Div,
        cx: &mut Context<Self>,
    ) -> Div {
        let theme = cx.theme();
        let open = !self.folded_sections.contains(id);
        let caret = if open {
            ApplicationUiIcon::CaretDown
        } else {
            ApplicationUiIcon::CaretLeft
        };
        v_flex()
            .flex_none()
            .child(
                h_flex()
                    .id(id)
                    .role(Role::Button)
                    .aria_expanded(open)
                    .h_5()
                    .px_1p5()
                    .gap_1()
                    .border_t_1()
                    .border_color(theme.list)
                    .bg(theme.button)
                    .text_color(theme.button_foreground)
                    .hover(|bar| bar.bg(theme.button_hover))
                    .child(div().truncate_start().child(title.into()))
                    .child(
                        svg()
                            .path(caret.path())
                            .size(px(16.0))
                            .flex_none()
                            .text_color(theme.button_foreground),
                    )
                    .on_click(cx.listener(move |viewer, _, _, cx| {
                        if !viewer.folded_sections.remove(id) {
                            viewer.folded_sections.insert(id);
                        }
                        cx.notify();
                    })),
            )
            .when(open, |section| section.child(content.p_1p5().gap_1p5()))
    }

    fn render_load_list(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let muted = cx.theme().muted_foreground;
        v_flex()
            .p_1p5()
            .gap_1()
            .children(self.loader.statuses().into_iter().map(|status| {
                let id = status.load_id;
                v_flex()
                    .child(
                        h_flex()
                            .gap_1()
                            .child(
                                div()
                                    .text_xs()
                                    .truncate_start()
                                    .child(file_name(&status.path)),
                            )
                            .child(
                                Button::new(("load-cancel", id))
                                    .ghost()
                                    .xsmall()
                                    .icon(ApplicationUiIcon::Close)
                                    .tooltip("Cancel")
                                    .on_click(
                                        cx.listener(move |viewer, _, _, _| {
                                            viewer.loader.cancel(id)
                                        }),
                                    ),
                            ),
                    )
                    .child(progress_bar(status.progress as f32 * 100.0, cx))
                    .child(div().text_xs().text_color(muted).child(status.stage))
            }))
    }

    /// One row per layer
    fn render_layer_list(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let muted = cx.theme().muted_foreground;
        let rows = v_flex()
            .when(self.layers.is_empty(), |list| {
                list.child(
                    div()
                        .p_1()
                        .text_xs()
                        .text_color(muted)
                        .child("No volumes open"),
                )
            })
            .children((0..self.layers.len()).map(|index| self.render_layer_row(index, cx)));
        let buttons = h_flex()
            .gap_1()
            .child(
                Button::new("layers-open")
                    .xsmall()
                    .icon(ApplicationUiIcon::FolderOpen)
                    .label("Open\u{2026}")
                    .on_click(cx.listener(|viewer, _, window, cx| viewer.open_files(window, cx))),
            )
            .when(self.layers.len() > 1, |buttons| {
                buttons.child(
                    Button::new("layers-sync")
                        .xsmall()
                        .icon(ApplicationUiIcon::SyncronizeAll)
                        .label("Sync all")
                        .tooltip("Move all layers to the position of the selected one")
                        .on_click(
                            cx.listener(|viewer, _, _, cx| viewer.synchronize_all_layers(cx)),
                        ),
                )
            });
        let content = v_flex().child(rows).child(buttons);
        self.section("layers", "Layers", content, cx)
    }

    /// Where the crosshair is and the value of each layer there
    fn render_crosshair(&self, cx: &mut Context<Self>) -> Option<Div> {
        let muted = cx.theme().muted_foreground;
        let display = &self.layers[self.selected_layer()?].display;
        let voxel = display
            .value_at_cursor()
            .map_or("Outside".to_string(), |([i, j, k], _)| {
                format!("{i}, {j}, {k}")
            });
        let values = self.layers.iter().enumerate().map(|(index, layer)| {
            let value = layer.display.value_at_cursor();
            let value = value.map_or("-".to_string(), |(_, value)| format_value(value));
            div()
                .when(!layer.visible, |item| item.text_color(muted))
                .when(index == self.selected_layer, |item| {
                    item.font_weight(FontWeight::SEMIBOLD)
                })
                .child(format!("{}: {value}", index + 1))
        });
        let content = v_flex()
            .text_xs()
            .child(
                ui::setting_row("Position", muted)
                    .child(format!("{} mm", format_position(display.cursor()))),
            )
            .child(ui::setting_row("Voxel", muted).child(voxel))
            .child(
                ui::setting_row("Value", muted)
                    .items_start()
                    .child(h_flex().flex_1().flex_wrap().gap_x_3().children(values)),
            );
        Some(self.section("crosshair", "Crosshair", content, cx))
    }

    /// A layers row in the layer list.
    fn render_layer_row(&self, index: usize, cx: &mut Context<Self>) -> HoverCard {
        let theme = cx.theme();
        let selected = index == self.selected_layer;
        let (active, active_text, hover, info) = (
            theme.accent,
            theme.accent_foreground,
            theme.button,
            theme.info,
        );
        let icon_color = if selected {
            active_text
        } else {
            theme.foreground
        };
        let muted = if selected {
            active_text.opacity(0.7)
        } else {
            theme.muted_foreground
        };
        let context = Some(shortcuts::VIEWER_CONTEXT);
        let layer = &self.layers[index];
        let display = &layer.display;
        let path = display.volume().path().to_path_buf();
        let drag = LayerDrag {
            index,
            name: display.name().into(),
        };
        let row = h_flex()
            .id(("layer-row", index))
            .group("layer-row")
            .relative()
            .gap_1()
            .h(px(24.0))
            .px_1()
            .map(|row| {
                if selected {
                    row.bg(active).text_color(active_text)
                } else {
                    row.hover(|row| row.bg(hover))
                }
            })
            .on_click(cx.listener(move |viewer, _, _, cx| viewer.select(index, cx)))
            .on_drag(drag, |drag, _, _, cx| cx.new(|_| drag.clone()))
            .drag_over::<LayerDrag>(move |style, _, _, _| style.border_t_2().border_color(info))
            .on_drop(cx.listener(move |viewer, drag: &LayerDrag, _, cx| {
                viewer.move_layer(drag.index, index, cx);
            }))
            .child(
                Button::new(("layer-visible", index))
                    .ghost()
                    .xsmall()
                    .text_color(icon_color)
                    .icon(if layer.visible {
                        ApplicationUiIcon::View
                    } else {
                        ApplicationUiIcon::ViewOff
                    })
                    .tooltip_with_action("Show or hide", &ToggleLayerVisibility, context)
                    .on_click(cx.listener(move |viewer, _, _, cx| {
                        let layer = &mut viewer.layers[index];
                        layer.visible = !layer.visible;
                        cx.notify();
                    })),
            )
            .child(
                div()
                    .w(px(14.0))
                    .text_xs()
                    .text_color(muted)
                    .child(format!("{}", index + 1)),
            )
            .child(div().w(px(18.0)).child(colormap_strip(
                display.colormap,
                display.label_mode(),
                3,
            )))
            .when(!display.geometry().anatomical, |row| {
                let can_switch = display.has_anatomical_transform();
                row.child(
                    Button::new(("layer-voxel-axes", index))
                        .ghost()
                        .xsmall()
                        .text_color(icon_color)
                        .icon(ApplicationUiIcon::VoxelAxes)
                        .disabled(!can_switch)
                        .tooltip("On voxel axes")
                        .on_click(cx.listener(move |viewer, _, _, cx| {
                            viewer.modify_display(index, |display| display.set_native(false), cx);
                        })),
                )
            })
            .children(self.scan_of(index).map(|scan| {
                div()
                    .text_xs()
                    .text_color(muted)
                    .child(format!("\u{2192}{}", scan + 1))
            }))
            .child(
                div()
                    .truncate_start()
                    .when(!layer.visible, |name| name.text_color(muted))
                    .child(strip_extension(&display.name()).to_string()),
            )
            .child(
                h_flex()
                    .absolute()
                    .right_0()
                    .h_full()
                    .px_1()
                    .bg(if selected { active } else { hover })
                    .invisible()
                    .group_hover("layer-row", |buttons| buttons.visible())
                    .child(
                        Button::new(("layer-reveal", index))
                            .ghost()
                            .xsmall()
                            .text_color(icon_color)
                            .icon(ApplicationUiIcon::FolderOpen)
                            .tooltip(REVEAL_LABEL)
                            .on_click(move |_, _, cx| {
                                // volumes from the command line can have relative paths
                                if let Ok(path) = std::path::absolute(&path) {
                                    cx.reveal_path(&path);
                                }
                            }),
                    )
                    .child(
                        Button::new(("layer-reload", index))
                            .ghost()
                            .xsmall()
                            .text_color(icon_color)
                            .icon(ApplicationUiIcon::Reload)
                            .tooltip_with_action("Reload from disk", &ReloadLayer, context)
                            .on_click(cx.listener(move |viewer, _, _, _| {
                                viewer.reload_layer(index);
                            })),
                    )
                    .child(
                        Button::new(("layer-close", index))
                            .ghost()
                            .xsmall()
                            .text_color(icon_color)
                            .icon(ApplicationUiIcon::Close)
                            .tooltip_with_action("Close", &CloseLayer, context)
                            .on_click(cx.listener(move |viewer, _, _, cx| {
                                viewer.close_layer(index, cx);
                            })),
                    ),
            );
        let details = layer_details(display);
        HoverCard::new(("layer-card", index))
            .anchor(Anchor::RightCenter)
            .trigger(row)
            .content(move |_, cx| layer_detail_card(&details, cx.theme().muted_foreground))
    }

    /// How many lightbox views and how far apart each view is
    fn render_lightbox_settings(&self, cx: &mut Context<Self>) -> Div {
        let muted = cx.theme().muted_foreground;
        let grid_label = |(columns, rows): (usize, usize)| format!("{columns} \u{d7} {rows}");
        let step_label = |step: usize| match step {
            1 => "1 step".to_string(),
            step => format!("{step} steps"),
        };
        ui::setting_row("Lightbox", muted)
            .child(
                Button::new("lightbox-grid")
                    .ghost()
                    .xsmall()
                    .label(grid_label(self.lightbox_grid))
                    .tooltip("Columns \u{d7} rows")
                    .dropdown_menu({
                        let viewer = cx.entity().downgrade();
                        move |menu, _, _| {
                            let choices = LIGHTBOX_GRIDS.map(|grid| (grid_label(grid), grid));
                            ui::add_choice_items(menu, &viewer, choices, |viewer, grid, _, cx| {
                                viewer.set_lightbox_grid(grid, cx);
                            })
                        }
                    }),
            )
            .child(
                Button::new("lightbox-step")
                    .ghost()
                    .xsmall()
                    .label(step_label(self.lightbox_step))
                    .tooltip("Step size")
                    .dropdown_menu({
                        let viewer = cx.entity().downgrade();
                        move |menu, _, _| {
                            let choices = LIGHTBOX_STEPS.map(|step| (step_label(step), step));
                            ui::add_choice_items(menu, &viewer, choices, |viewer, step, _, cx| {
                                viewer.lightbox_step = step;
                                cx.notify();
                            })
                        }
                    }),
            )
    }

    /// Curve of the selected layer and the frame that all layers show if time series
    fn render_time_settings(&self, cx: &mut Context<Self>) -> Option<Div> {
        let slider = self.frame_slider.as_ref()?;
        let muted = cx.theme().muted_foreground;
        let playing = self.playback_task.is_some();
        let viewer = cx.entity().downgrade();
        let curve = self
            .selected_layer()
            .and_then(|index| self.render_time_curve(index, cx));
        let playback = h_flex()
            .gap_1()
            .child(
                Button::new("play")
                    .xsmall()
                    .icon(if playing {
                        ApplicationUiIcon::Pause
                    } else {
                        ApplicationUiIcon::Play
                    })
                    .label(if playing { "Pause" } else { "Play" })
                    .selected(playing)
                    .tooltip_with_action(
                        "Play the frames",
                        &TogglePlayback,
                        Some(shortcuts::VIEWER_CONTEXT),
                    )
                    .on_click(cx.listener(|viewer, _, window, cx| {
                        viewer.toggle_playback(&TogglePlayback, window, cx);
                    })),
            )
            .child(
                Button::new("frame-rate")
                    .ghost()
                    .xsmall()
                    .label(format!("{} fps", self.playback_frames_per_second))
                    .tooltip("Frames per second")
                    .dropdown_menu(move |menu, _, _| {
                        let choices =
                            PLAYBACK_FRAME_RATES.map(|rate| (format!("{rate} fps"), rate));
                        ui::add_choice_items(menu, &viewer, choices, |viewer, rate, window, cx| {
                            viewer.set_frames_per_second(rate, window, cx);
                        })
                    }),
            )
            .child(div().flex_1())
            .child(div().text_xs().child("Frame"))
            .child(
                div()
                    .w(px(36.0))
                    .child(Input::new(&self.frame_input).xsmall()),
            )
            .child(
                div()
                    .text_xs()
                    .child(format!("of {}", slider.last_frame + 1)),
            );
        let content = v_flex()
            .children(curve)
            .child(
                v_flex()
                    .child(Slider::new(&slider.state))
                    .when(slider.last_frame < MAXIMUM_FRAME_TICKS, |frames| {
                        frames.child(frame_ticks(slider.last_frame, muted))
                    }),
            )
            .child(playback);
        Some(self.section("time", "Time", content, cx))
    }

    /// Settings shared by all layers. Empty unless there is something to set
    fn render_view_settings(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let muted = cx.theme().muted_foreground;
        let show_synchronization_modes = !self.layout.is_overlaid() && self.cursor_synchronization;
        let lightbox = matches!(self.layout, Layout::Lightbox(_));
        if !show_synchronization_modes && !lightbox {
            return div();
        }
        let lightbox_settings = lightbox.then(|| self.render_lightbox_settings(cx));
        let mode_button = |id: &'static str, label: &'static str, mode: SynchronizationMode| {
            Button::new(id)
                .xsmall()
                .flex_1()
                .label(label)
                .selected(self.sync_mode == mode)
                .on_click(cx.listener(move |viewer, _, _, cx| {
                    viewer.sync_mode = mode;
                    viewer.synchronize_cursors_from_first();
                    cx.notify();
                }))
        };
        let content =
            v_flex()
                .children(lightbox_settings)
                .when(show_synchronization_modes, |settings| {
                    settings.child(
                        ui::setting_row("Sync", muted)
                            .child(mode_button(
                                "sync-world",
                                "World",
                                SynchronizationMode::World,
                            ))
                            .child(mode_button(
                                "sync-proportional",
                                "Proportional",
                                SynchronizationMode::Normalized,
                            )),
                    )
                });
        self.section("view", "View", content, cx)
    }
}

fn frame_ticks(last_frame: usize, color: Hsla) -> impl IntoElement {
    div()
        .relative()
        .w_full()
        .h(px(4.0))
        .children((0..=last_frame).map(move |frame| {
            div()
                .absolute()
                .top_0()
                .h_full()
                .w(px(1.0))
                .left(relative(frame as f32 / last_frame as f32))
                .bg(color)
        }))
}

fn layer_details(display: &VolumeDisplay) -> Vec<(&'static str, String)> {
    let metadata = display.volume().metadata();
    let geometry = display.geometry();
    let in_file = display.volume().geometry(GeometryOptions {
        native: false,
        assume_millimeters: true,
    });
    let (axes, origin) = match in_file {
        Ok(in_file) if in_file.anatomical => {
            let ([i, j, k], tilt) = in_file.voxel_axes();
            let mut axes = format!("I \u{2192} {i}, J \u{2192} {j}, K \u{2192} {k}");
            if tilt >= 0.05 {
                axes += &format!(", tilted {tilt:.1}\u{b0}");
            }
            let origin = format!("{} mm", format_position(in_file.origin()));
            (axes, origin)
        }
        _ => ("Not in the file".to_string(), "Not in the file".to_string()),
    };
    vec![
        ("File", display.name()),
        (
            "Size",
            format!(
                "{} x {} x {}",
                metadata.width(),
                metadata.height(),
                metadata.depth()
            ),
        ),
        (
            "Voxel",
            format!(
                "{} x {} x {} {}",
                format_value(metadata.spacing[0]),
                format_value(metadata.spacing[1]),
                format_value(metadata.spacing[2]),
                geometry.unit_name
            ),
        ),
        ("Axes", axes),
        ("Origin", origin),
        ("Frames", metadata.timepoints().to_string()),
        ("Type", metadata.data_type.name().to_string()),
        ("Format", metadata.format.name().to_string()),
        ("Transform", geometry.transform_name.to_string()),
        ("Path", display.volume().path().display().to_string()),
    ]
}

#[derive(Clone)]
struct LayerDrag {
    index: usize,
    name: SharedString,
}

impl Render for LayerDrag {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        div()
            .px_2()
            .py_1()
            .rounded_sm()
            .bg(cx.theme().secondary)
            .text_xs()
            .child(self.name.clone())
    }
}

/// The hover card with a layer's details
fn layer_detail_card(details: &[(&'static str, String)], muted: Hsla) -> Div {
    v_flex()
        .w(px(360.0))
        .gap_1()
        .text_xs()
        .children(details.iter().map(|(label, value)| {
            h_flex()
                .gap_2()
                .items_start()
                .child(div().w(px(80.0)).text_color(muted).child(*label))
                .child(div().flex_1().min_w_0().child(value.clone()))
        }))
}

fn file_name(path: &Path) -> String {
    path.file_name()
        .map(|name| name.to_string_lossy().into_owned())
        .unwrap_or_default()
}
