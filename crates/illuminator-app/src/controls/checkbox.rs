//! Checkbox with label.

use gpui::prelude::*;
use gpui::{App, ElementId, Role, SharedString, Window, div, svg};
use std::rc::Rc;

use crate::theme::ActiveTheme;

use super::{CHECKMARK_ICON, h_flex};

type ToggleHandler = Rc<dyn Fn(&bool, &mut Window, &mut App)>;

#[derive(IntoElement)]
pub struct Checkbox {
    id: ElementId,
    label: Option<SharedString>,
    checked: bool,
    disabled: bool,
    toggle_handler: Option<ToggleHandler>,
}

impl Checkbox {
    pub fn new(id: impl Into<ElementId>) -> Self {
        Self {
            id: id.into(),
            label: None,
            checked: false,
            disabled: false,
            toggle_handler: None,
        }
    }

    pub fn label(mut self, label: impl Into<SharedString>) -> Self {
        self.label = Some(label.into());
        self
    }

    pub fn checked(mut self, checked: bool) -> Self {
        self.checked = checked;
        self
    }

    pub fn disabled(mut self, disabled: bool) -> Self {
        self.disabled = disabled;
        self
    }

    /// `handler` receives the new state.
    pub fn on_click(mut self, handler: impl Fn(&bool, &mut Window, &mut App) + 'static) -> Self {
        self.toggle_handler = Some(Rc::new(handler));
        self
    }
}

impl RenderOnce for Checkbox {
    fn render(self, _: &mut Window, cx: &mut App) -> impl IntoElement {
        let theme = cx.theme();
        let checked = self.checked;
        let indicator = div()
            .size_3p5()
            .flex_none()
            .flex()
            .items_center()
            .justify_center()
            .rounded_sm()
            .border_1()
            .map(|indicator| {
                if checked {
                    indicator.border_color(theme.input_border).bg(theme.primary)
                } else {
                    indicator
                        .border_color(theme.input_border)
                        .bg(theme.secondary)
                }
            })
            .when(checked, |indicator| {
                indicator.child(
                    svg()
                        .path(CHECKMARK_ICON)
                        .size_2p5()
                        .text_color(theme.primary_foreground),
                )
            });
        h_flex()
            .id(self.id)
            .role(Role::CheckBox)
            .gap_1p5()
            .text_sm()
            .child(indicator)
            .children(self.label)
            .when(self.disabled, |row| row.opacity(0.5))
            .when_some(
                self.toggle_handler.filter(|_| !self.disabled),
                |row, handler| row.on_click(move |_, window, cx| handler(&!checked, window, cx)),
            )
    }
}
