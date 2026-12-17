//! Settings dialog/window.

use gpui::prelude::FluentBuilder;
use gpui::*;

use crate::controls::window_frame::{draws_title_bar, window_options};
use crate::controls::{
    Button, Checkbox, Input, InputEvent, InputState, Slider, SliderEvent, SliderState, WindowFrame,
    h_flex, v_flex,
};
use crate::settings::{self, DisplayWindowPreset, Settings};
use crate::shortcuts::{self, CloseWindow, window_preset_keys};
use crate::theme::{self, ActiveTheme};
use crate::ui::{self, parse_value, title_bar};

const WINDOW_SIZE: (f32, f32) = (560.0, 650.0);
const SIDEBAR_WIDTH: f32 = 120.0;
const KEYS_WIDTH: f32 = 32.0;
const NUMBER_BOX_WIDTH: f32 = 72.0;
const REMOVE_BUTTON_WIDTH: f32 = 56.0;

// this should make it easy to add more pages in the future.
#[derive(Clone, Copy, PartialEq)]
enum Page {
    WindowPresets,
    Display,
}

impl Page {
    const ALL: [Page; 2] = [Page::WindowPresets, Page::Display];

    fn title(self) -> &'static str {
        match self {
            Page::WindowPresets => "Window Presets",
            Page::Display => "Display",
        }
    }
}

/// The text fields of one custom window preset
struct PresetRow {
    name: Entity<InputState>,
    low: Entity<InputState>,
    high: Entity<InputState>,
    _subscriptions: Vec<Subscription>,
}

pub struct SettingsWindow {
    focus_handle: FocusHandle,
    page: Page,
    presets: Vec<PresetRow>,
    default_opacity: Entity<SliderState>,
    error: Option<SharedString>,
}

impl SettingsWindow {
    /// Open settings window, or bring it to the front
    pub fn open(cx: &mut App) {
        cx.defer(|cx| {
            let existing = cx
                .windows()
                .into_iter()
                .find_map(|handle| handle.downcast::<Self>());
            if let Some(handle) = existing
                && handle
                    .update(cx, |_, window, _| window.activate_window())
                    .is_ok()
            {
                return;
            }
            let (width, height) = WINDOW_SIZE;
            let options = WindowOptions {
                window_bounds: Some(WindowBounds::Windowed(Bounds::centered(
                    None,
                    size(px(width), px(height)),
                    cx,
                ))),
                app_id: Some("illuminator".into()),
                ..window_options("Settings")
            };
            let opening = cx.open_window(options, |window, cx| {
                window.set_rem_size(cx.theme().font_size);
                crate::native::prepare_window(window, cx);
                cx.new(|cx| Self::new(window, cx))
            });
            cx.spawn(async move |_| {
                if let Err(error) = opening.await {
                    eprintln!("Illuminator: cannot open the settings window: {error}");
                }
            })
            .detach();
        });
    }

    fn new(window: &mut Window, cx: &mut Context<Self>) -> Self {
        let focus_handle = cx.focus_handle();
        focus_handle.focus(window, cx);
        let opacity = cx.global::<Settings>().default_opacity;
        let default_opacity =
            cx.new(|_| SliderState::new().step(5.0).default_value(opacity * 100.0));
        cx.subscribe(&default_opacity, |settings_window, _, event, cx| {
            let SliderEvent::Change(percent) = event;
            cx.global_mut::<Settings>().default_opacity = percent / 100.0;
            settings_window.write(cx);
        })
        .detach();
        let mut settings_window = Self {
            focus_handle,
            page: Page::WindowPresets,
            presets: Vec::new(),
            default_opacity,
            error: None,
        };
        settings_window.add_saved_rows(window, cx);
        settings_window
    }

    /// One row of text fields for each saved preset
    fn add_saved_rows(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        for preset in cx.global::<Settings>().window_presets.clone() {
            let texts = [preset.name, preset.low.to_string(), preset.high.to_string()];
            self.add_row(texts, window, cx);
        }
    }

    fn restore_default_presets(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        settings::restore_default_presets(&mut cx.global_mut::<Settings>().window_presets);
        self.presets.clear();
        self.add_saved_rows(window, cx);
        self.write(cx);
    }

    fn add_row(&mut self, texts: [String; 3], window: &mut Window, cx: &mut Context<Self>) {
        let fields = texts.map(|text| cx.new(|cx| InputState::new(window, cx).default_value(text)));
        let subscriptions = fields
            .iter()
            .map(|field| cx.subscribe(field, Self::on_field_event))
            .collect();
        let [name, low, high] = fields;
        self.presets.push(PresetRow {
            name,
            low,
            high,
            _subscriptions: subscriptions,
        });
    }

    /// Saves when the user leaves a field or presses enter in it
    fn on_field_event(
        &mut self,
        _: Entity<InputState>,
        event: &InputEvent,
        cx: &mut Context<Self>,
    ) {
        if matches!(event, InputEvent::Blur | InputEvent::PressEnter { .. }) {
            self.save(cx);
        }
    }

    /// Saves only when every row is complete
    fn save(&mut self, cx: &mut Context<Self>) {
        let mut presets = Vec::new();
        for (number, row) in self.presets.iter().enumerate() {
            let name = row.name.read(cx).value().trim().to_string();
            let low = parse_value(&row.low.read(cx).value());
            let high = parse_value(&row.high.read(cx).value());
            match (low, high) {
                (Some(low), Some(high)) if !name.is_empty() && low < high => {
                    presets.push(DisplayWindowPreset { name, low, high });
                }
                _ => {
                    let message =
                        format!("Preset {} needs a name and a correct interval", number + 1);
                    self.error = Some(message.into());
                    cx.notify();
                    return;
                }
            }
        }
        cx.global_mut::<Settings>().window_presets = presets;
        self.write(cx);
    }

    /// Writes settings file
    fn write(&mut self, cx: &mut Context<Self>) {
        self.error = settings::save(cx.global::<Settings>())
            .err()
            .map(|error| format!("Could not save settings: {error}").into());
        cx.notify();
    }

    fn render_sidebar(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = cx.theme();
        v_flex()
            .w(px(SIDEBAR_WIDTH))
            .py_3()
            .border_r_1()
            .border_color(theme.border)
            .children(Page::ALL.into_iter().map(|page| {
                div()
                    .id(page.title())
                    .px_4()
                    .py_2()
                    .when_else(
                        page == self.page,
                        |item| item.bg(theme.secondary_active),
                        |item| item.hover(|item| item.bg(theme.secondary_hover)),
                    )
                    .on_click(cx.listener(move |settings, _, _, cx| {
                        settings.page = page;
                        cx.notify();
                    }))
                    .child(page.title())
            }))
    }

    fn render_window_presets(&self, cx: &mut Context<Self>) -> Div {
        let theme = cx.theme();
        let header = h_flex()
            .gap_2()
            .child(div().w(px(KEYS_WIDTH)))
            .child(div().flex_1().text_center().child("Name"))
            .child(div().w(px(NUMBER_BOX_WIDTH)).text_center().child("Low"))
            .child(div().w(px(NUMBER_BOX_WIDTH)).text_center().child("High"))
            .child(div().w(px(REMOVE_BUTTON_WIDTH)));
        let rows = self.presets.iter().enumerate().map(|(index, row)| {
            h_flex()
                .gap_2()
                .child(
                    div()
                        .w(px(KEYS_WIDTH))
                        .text_right()
                        .text_color(theme.muted_foreground)
                        .children(window_preset_keys(index)),
                )
                .child(div().flex_1().child(Input::new(&row.name).xsmall()))
                .child(
                    div()
                        .w(px(NUMBER_BOX_WIDTH))
                        .child(Input::new(&row.low).xsmall()),
                )
                .child(
                    div()
                        .w(px(NUMBER_BOX_WIDTH))
                        .child(Input::new(&row.high).xsmall()),
                )
                .child(
                    div().w(px(REMOVE_BUTTON_WIDTH)).child(
                        Button::new(("remove-preset", index))
                            .outline()
                            .xsmall()
                            .label("Remove")
                            .on_click(cx.listener(move |settings, _, _, cx| {
                                settings.presets.remove(index);
                                settings.save(cx);
                            })),
                    ),
                )
        });
        v_flex()
            .gap_2()
            .child(section_title("Window Presets", cx))
            .children((!self.presets.is_empty()).then_some(header))
            .children(rows)
            .child(
                h_flex()
                    .gap_2()
                    .child(div().w(px(KEYS_WIDTH)))
                    .child(
                        Button::new("add-preset")
                            .outline()
                            .xsmall()
                            .label("Add preset")
                            .on_click(cx.listener(|settings, _, window, cx| {
                                settings.add_row(Default::default(), window, cx);
                                cx.notify();
                            })),
                    )
                    .child(
                        Button::new("restore-presets")
                            .outline()
                            .xsmall()
                            .label("Restore defaults")
                            .on_click(cx.listener(|settings_window, _, window, cx| {
                                settings_window.restore_default_presets(window, cx);
                            })),
                    ),
            )
            .children(
                self.error
                    .clone()
                    .map(|error| div().text_xs().text_color(theme.danger).child(error)),
            )
    }

    /// What a layer starts with when it is opened
    fn render_new_layers(&self, cx: &mut Context<Self>) -> Div {
        let muted = cx.theme().muted_foreground;
        let settings = cx.global::<Settings>();
        let (opacity, colormap) = (settings.default_opacity, settings.default_colormap());
        let settings_window = cx.entity().downgrade();
        let colormaps = ui::colormap_button("default-colormap", colormap, move |colormap, cx| {
            let _ = settings_window.update(cx, |settings_window, cx| {
                cx.global_mut::<Settings>().default_colormap = colormap.id().into();
                settings_window.write(cx);
            });
        });
        v_flex()
            .gap_2()
            .child(section_title("New Layers", cx))
            .child(
                ui::setting_row("Opacity", muted)
                    .child(div().w(px(200.0)).child(Slider::new(&self.default_opacity)))
                    .child(div().text_xs().child(format!("{:.0}%", opacity * 100.0))),
            )
            .child(ui::setting_row("Colormap", muted).child(div().w(px(200.0)).child(colormaps)))
            .child(
                div()
                    .text_xs()
                    .text_color(muted)
                    .child("Opacity is only used on layers that are on top of another one."),
            )
    }

    fn render_display(&self, cx: &mut Context<Self>) -> Div {
        let theme = cx.theme();
        v_flex().gap_2().child(section_title("Display", cx)).child(
            Checkbox::new("nearest-neighbor")
                .label("Nearest-neighbor interpolation")
                .checked(cx.global::<Settings>().nearest_neighbor)
                .on_click(cx.listener(|settings_window, checked: &bool, _, cx| {
                    cx.global_mut::<Settings>().nearest_neighbor = *checked;
                    settings_window.write(cx);
                })),
        )
        .child(
            div()
                .text_xs()
                .text_color(theme.muted_foreground)
                .child("Uses the value of the nearest voxel instead of trilinear interpolation between the surrounding voxels. Label maps always use nearest-neighbor.")
        )
        .child(self.render_new_layers(cx).pt_4())
        .children(
            self.error
            .clone()
            .map(|error| div().text_xs().text_color(theme.danger).child(error))
        )
    }
}

impl Render for SettingsWindow {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let page = match self.page {
            Page::WindowPresets => self.render_window_presets(cx),
            Page::Display => self.render_display(cx),
        };
        let root = theme::window_root(v_flex(), cx)
            .text_sm()
            .track_focus(&self.focus_handle)
            .key_context(shortcuts::SETTINGS_WINDOW_CONTEXT)
            .on_action(cx.listener(|_, _: &CloseWindow, window, _| window.remove_window()))
            .when(draws_title_bar(window), |root| {
                root.child(title_bar("Settings"))
            })
            .child(
                div()
                    .flex()
                    .flex_1()
                    .min_h_0()
                    .child(self.render_sidebar(cx))
                    .child(
                        div()
                            .id("settings-page")
                            .flex_1()
                            .min_w_0()
                            .overflow_y_scroll()
                            .px_6()
                            .py_4()
                            .child(page),
                    ),
            );
        WindowFrame::new(root)
    }
}

fn section_title(title: &'static str, cx: &App) -> Div {
    h_flex()
        .gap_2()
        .child(div().font_weight(FontWeight::BOLD).child(title))
        .child(div().flex_1().h(px(1.0)).bg(cx.theme().ring))
}
