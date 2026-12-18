//! Modal dialogs
//! Window that shous one [`DialogLayer`] and renders it as a child of the root element.

use gpui::prelude::*;
use gpui::{
    AnyElement, App, Context, DismissEvent, Entity, EventEmitter, FocusHandle, KeyBinding,
    MouseButton, Pixels, SharedString, Subscription, Window, actions, anchored, deferred, div,
    point,
};
use std::rc::Rc;

use crate::theme::ActiveTheme;

use super::input::{FocusNextField, FocusPreviousField, SelectAll};
use super::{Button, h_flex, v_flex};

const DIALOG_CONTEXT: &str = "Dialog";

actions!(
    dialog,
    [
        /// Closes the open dialog
        DismissDialog
    ]
);

pub(super) fn bind_keys(cx: &mut App) {
    cx.bind_keys([KeyBinding::new(
        "escape",
        DismissDialog,
        Some(DIALOG_CONTEXT),
    )]);
}

type ContentBuilder = Rc<dyn Fn(&mut Window, &mut App) -> AnyElement>;

struct ActiveDialog {
    title: SharedString,
    width: Pixels,
    content: ContentBuilder,
    previous_focus: Option<FocusHandle>,
    _dismissal: Option<Subscription>,
}

pub struct DialogLayer {
    active: Option<ActiveDialog>,
    focus_handle: FocusHandle,
}

impl DialogLayer {
    pub fn new(cx: &mut Context<Self>) -> Self {
        Self {
            active: None,
            focus_handle: cx.focus_handle(),
        }
    }

    /// Shows a dialog with body `content` that builds on every frame
    pub fn open(
        &mut self,
        title: impl Into<SharedString>,
        width: Pixels,
        content: impl Fn(&mut Window, &mut App) -> AnyElement + 'static,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        // a dialog that replaces another one gives the focus back to what had it before both
        let previous_focus = match self.active.take() {
            Some(replaced) => replaced.previous_focus,
            None => window.focused(cx),
        };
        self.active = Some(ActiveDialog {
            title: title.into(),
            width,
            content: Rc::new(content),
            previous_focus,
            _dismissal: None,
        });
        self.focus_handle.focus(window, cx);
        cx.notify();
    }

    /// Shows `view` as the body of a dialog that closes when the view emits [`DismissEvent`]
    pub fn open_view<V: Render + EventEmitter<DismissEvent>>(
        &mut self,
        title: impl Into<SharedString>,
        width: Pixels,
        view: Entity<V>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let dismissal = cx.subscribe_in(&view, window, |layer, _, _: &DismissEvent, window, cx| {
            layer.close(window, cx);
        });
        self.open(
            title,
            width,
            move |_, _| view.clone().into_any_element(),
            window,
            cx,
        );
        if let Some(active) = &mut self.active {
            active._dismissal = Some(dismissal);
        }
    }

    /// Moves the focus with `step` past the fields behind the dialog
    fn move_focus(
        &mut self,
        step: fn(&mut Window, &mut App),
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        cx.stop_propagation();
        step(window, cx);
        while !self.focus_handle.contains_focused(window, cx) {
            step(window, cx);
        }
        window.dispatch_action(Box::new(SelectAll), cx);  // typing replaces old text
    }

    pub fn close(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(dialog) = self.active.take() {
            if let Some(focus) = dialog.previous_focus {
                focus.focus(window, cx);
            }
            cx.notify();
        }
    }
}

impl Render for DialogLayer {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let Some(dialog) = &self.active else {
            return div().into_any_element();
        };
        let theme = cx.theme();
        let viewport = window.viewport_size();
        let content = (dialog.content)(window, cx);
        let panel = v_flex()
            .id("dialog")
            .track_focus(&self.focus_handle)
            .key_context(DIALOG_CONTEXT)
            .on_action(cx.listener(|layer, _: &DismissDialog, window, cx| layer.close(window, cx)))
            .capture_action(cx.listener(|layer, _: &FocusNextField, window, cx| {
                layer.move_focus(Window::focus_next, window, cx)
            }))
            .capture_action(cx.listener(|layer, _: &FocusPreviousField, window, cx| {
                layer.move_focus(Window::focus_prev, window, cx)
            }))
            // presses inside the panel musnt reach the backdrop
            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
            .w(dialog.width)
            .max_h(viewport.height * 0.9)
            .p_4()
            .gap_3()
            .rounded(theme.radius_lg)
            .border_1()
            .border_color(theme.border)
            .bg(theme.background)
            .text_color(theme.foreground)
            .child(
                h_flex()
                    .justify_between()
                    .child(
                        div()
                            .text_sm()
                            .font_weight(gpui::FontWeight::SEMIBOLD)
                            .child(dialog.title.clone()),
                    )
                    .child(
                        Button::new("dialog-close")
                            .ghost()
                            .xsmall()
                            .label("\u{2715}")
                            .on_click(cx.listener(|layer, _, window, cx| layer.close(window, cx))),
                    ),
            )
            .child(
                div()
                    .id("dialog-body")
                    .min_h_0()
                    .overflow_y_scroll()
                    .child(content),
            );
        // The backdrop covers the window content but not a client-side frame's shadow margin.
        let insets = super::window_frame::content_insets(window);
        deferred(
            anchored().position(point(insets.left, insets.top)).child(
                div()
                    .id("dialog-backdrop")
                    .occlude()
                    .w(viewport.width - insets.left - insets.right)
                    .h(viewport.height - insets.top - insets.bottom)
                    .flex()
                    .items_center()
                    .justify_center()
                    .bg(gpui::black().opacity(0.4))
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(|layer, _, window, cx| layer.close(window, cx)),
                    )
                    .child(panel),
            ),
        )
        // menus opened inside the dialog use priority 2!
        .with_priority(1)
        .into_any_element()
    }
}
