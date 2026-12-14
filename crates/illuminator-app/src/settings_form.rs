//! Settings dialog.

use gpui::*;

use crate::assets::ApplicationUiIcon;
use crate::controls::{Button, Input, InputState, h_flex, v_flex};
use crate::settings::{self, CustomWindowPreset, Settings};
use crate::shortcuts::window_preset_keys;
use crate::theme::ActiveTheme;
use crate::ui::parse_value;

const NUMBER_BOX_WIDTH: f32 = 72.0;

struct PresetRow {
    name: Entity<InputState>,
    low: Entity<InputState>,
    high: Entity<InputState>,
}

pub struct SettingsForm {
    presets: Vec<PresetRow>,
    error: Option<SharedString>,
}

impl SettingsForm {
    pub fn new(window: &mut Window, cx: &mut Context<Self>) -> Self {
        let saved = cx.global::<Settings>().window_presets.clone();
        let mut form = Self {
            presets: Vec::new(),
            error: None,
        };

        for preset in saved {
            let texts = [preset.name, preset.low.to_string(), preset.high.to_string()];
            form.add_row(texts, window, cx);
        }
        form
    }

    fn add_row(
        &mut self,
        [name, low, high]: [String; 3],
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let mut field = |text: String| cx.new(|cx| InputState::new(window, cx).default_value(text));
        self.presets.push(PresetRow {
            name: field(name),
            low: field(low),
            high: field(high),
        });
    }

    fn save(&mut self, cx: &mut Context<Self>) {
        let mut presets = Vec::new();

        for (number, row) in self.presets.iter().enumerate() {
            let name = row.name.read(cx).value().trim().to_string();
            let low = parse_value(&row.low.read(cx).value());
            let high = parse_value(&row.high.read(cx).value());
            match (low, high) {
                (Some(low), Some(high)) if !name.is_empty() && low < high => {
                    presets.push(CustomWindowPreset { name, low, high });
                }
                _ => {
                    let message =
                        format!("Preset {} needs name and a correct interval", number + 1);
                    self.error = Some(message.into());
                    cx.notify();
                    return;
                }
            }
        }

        cx.global_mut::<Settings>().window_presets = presets;
        if let Err(error) = settings::save(cx.global::<Settings>()) {
            self.error = Some(format!("Could not save settings: {error}").into());
            cx.notify();
            return;
        }
        cx.emit(DismissEvent);
    }
}

impl Render for SettingsForm {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = cx.theme();
        let header = h_flex()
            .gap_2()
            .text_xs()
            .text_color(theme.muted_foreground)
            .child(div().flex_1().child("Name"))
            .child(div().w(px(NUMBER_BOX_WIDTH)).child("Low"))
            .child(div().w(px(NUMBER_BOX_WIDTH)).child("High"))
            .child(div().w(px(56.0)).child("Shortcut"))
            .child(div().w(px(20.0)));
        let rows = self.presets.iter().enumerate().map(|(index, row)| {
            h_flex()
                .gap_2()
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
                    div()
                        .w(px(56.0))
                        .text_xs()
                        .text_color(theme.muted_foreground)
                        .children(window_preset_keys(index)),
                )
                .child(
                    Button::new(("remove-preset", index))
                        .ghost()
                        .xsmall()
                        .icon(ApplicationUiIcon::Close)
                        .tooltip("Remove")
                        .on_click(cx.listener(move |form, _, _, cx| {
                            form.presets.remove(index);
                            cx.notify();
                        })),
                )
        });
        v_flex()
            .gap_2()
            .text_sm()
            .child("Window Presets")
            .children((!self.presets.is_empty()).then_some(header))
            .children(rows)
            .child(
                h_flex().child(
                    Button::new("add-preset")
                        .xsmall()
                        .label("Add preset")
                        .on_click(cx.listener(|form, _, window, cx| {
                            form.add_row(Default::default(), window, cx);
                            cx.notify();
                        })),
                ),
            )
            .children(
                self.error
                    .clone()
                    .map(|error| div().text_xs().text_color(theme.danger).child(error)),
            )
            .child(
                h_flex().justify_end().child(
                    Button::new("save")
                        .small()
                        .primary()
                        .label("Save")
                        .on_click(cx.listener(|form, _, _, cx| form.save(cx))),
                ),
            )
    }
}

impl EventEmitter<DismissEvent> for SettingsForm {}
