//! Hover text.

use gpui::prelude::*;
use gpui::{Action, AnyView, App, Context, KeyContext, SharedString, Window, div};
use std::time::Duration;

use super::{ActiveTheme, h_flex};

pub const TOOLTIP_DELAY: Duration = Duration::from_millis(450);

pub struct Tooltip {
    text: SharedString,
    keystrokes: Option<SharedString>,
}

impl Tooltip {
    pub fn text(
        text: impl Into<SharedString>,
    ) -> impl Fn(&mut Window, &mut App) -> AnyView + 'static {
        let text = text.into();
        move |_, cx| {
            let text = text.clone();
            cx.new(|_| Tooltip {
                text,
                keystrokes: None,
            })
            .into()
        }
    }

    pub fn with_action(
        text: impl Into<SharedString>,
        action: &dyn Action,
        context: Option<&str>,
    ) -> impl Fn(&mut Window, &mut App) -> AnyView + 'static {
        let text = text.into();
        let action = action.boxed_clone();
        let context = context.and_then(|context| KeyContext::parse(context).ok());
        move |window, cx| {
            let binding = match &context {
                Some(context) => window.highest_precedence_binding_for_action_in_context(
                    action.as_ref(),
                    context.clone(),
                ),
                None => window.highest_precedence_binding_for_action(action.as_ref()),
            };
            let os = cx.platform_info().os;
            let keystrokes = binding.map(|binding| {
                let keys: Vec<String> = binding
                    .keystrokes()
                    .iter()
                    .map(|keystroke| keystroke.display(os).to_string())
                    .collect();
                SharedString::from(keys.join(" "))
            });
            let text = text.clone();
            cx.new(|_| Tooltip { text, keystrokes }).into()
        }
    }
}

impl Render for Tooltip {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = cx.theme();
        h_flex()
            .gap_2()
            .px_2()
            .py_1()
            .rounded(theme.radius)
            .border_1()
            .border_color(theme.border)
            .bg(theme.popover)
            .text_color(theme.popover_foreground)
            .font_family(theme.font_family.clone()) // drawn outside the element's tree, so we should set our own font
            .text_xs()
            .shadow_md()
            .child(self.text.clone())
            .when_some(self.keystrokes.clone(), |row, keys| {
                row.child(div().text_color(theme.muted_foreground).child(keys))
            })
    }
}
