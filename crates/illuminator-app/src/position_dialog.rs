//! The dialog for moving the crosshair to typed coordinates.

use gpui::*;
use illuminator_core::geometry::Point3D;

use crate::controls::{Input, InputEvent, InputState, SelectAll, v_flex};
use crate::theme::ActiveTheme;
use crate::ui::{format_position, parse_value};
use crate::viewer::Viewer;

pub struct PositionDialog {
    viewer: WeakEntity<Viewer>,
    input: Entity<InputState>,
    error: Option<&'static str>,
    _input_events: Subscription,
}

impl PositionDialog {
    pub fn new(
        current: Point3D,
        viewer: WeakEntity<Viewer>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let input = cx.new(|cx| {
            let mut input = InputState::new(window, cx).default_value(format_position(current));
            input.select_all(&SelectAll, window, cx); // typing replaces the old position
            input
        });
        let input_events = cx.subscribe(&input, |form: &mut Self, _, event, cx| {
            if matches!(event, InputEvent::PressEnter { .. }) {
                form.go(cx);
            }
        });
        Self {
            viewer,
            input,
            error: None,
            _input_events: input_events,
        }
    }

    fn go(&mut self, cx: &mut Context<Self>) {
        let Some(position) = parse_position(&self.input.read(cx).value()) else {
            self.error = Some("Type three numbers, for example 12.5, -30, 8");
            cx.notify();
            return;
        };
        match self
            .viewer
            .update(cx, |viewer, cx| viewer.go_to_position(position, cx))
        {
            Ok(false) => {
                self.error = Some("That is outside the volume");
                cx.notify();
            }
            _ => cx.emit(DismissEvent),
        }
    }
}

impl Focusable for PositionDialog {
    fn focus_handle(&self, cx: &App) -> FocusHandle {
        self.input.focus_handle(cx)
    }
}

impl EventEmitter<DismissEvent> for PositionDialog {}

impl Render for PositionDialog {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = cx.theme();
        v_flex()
            .gap_2()
            .text_sm()
            .child(Input::new(&self.input).small())
            .child(
                div()
                    .text_xs()
                    .text_color(theme.muted_foreground)
                    .child("X, Y, Z in mm"),
            )
            .children(
                self.error
                    .map(|error| div().text_xs().text_color(theme.danger).child(error)),
            )
    }
}

fn parse_position(text: &str) -> Option<Point3D> {
    let mut parts: Vec<&str> = text
        .split(|c: char| c.is_whitespace() || c == ';')
        .map(|part| part.trim_matches(','))
        .filter(|part| !part.is_empty())
        .collect();
    if parts.len() != 3 {
        parts = text.split(',').collect();
    }
    let [x, y, z] = parts[..] else {
        return None;
    };
    Some(Point3D::new(
        parse_value(x)?,
        parse_value(y)?,
        parse_value(z)?,
    ))
}

#[cfg(test)]
mod tests {
    use super::{Point3D, parse_position};

    #[test]
    fn typed_positions() {
        for (text, [x, y, z]) in [
            ("1, -2.5, 3", [1.0, -2.5, 3.0]),
            ("1,-2.5,3", [1.0, -2.5, 3.0]),
            ("1,2, 3", [1.0, 2.0, 3.0]),
            (" 1 -2.5  3 ", [1.0, -2.5, 3.0]),
            ("1 , 2 , 3", [1.0, 2.0, 3.0]),
            ("1,5 -2,5 3", [1.5, -2.5, 3.0]),
            ("1,5; -2,5; 3,0", [1.5, -2.5, 3.0]),
            ("1,5, -2,5, 3,0", [1.5, -2.5, 3.0]),
        ] {
            assert_eq!(parse_position(text), Some(Point3D::new(x, y, z)), "{text}");
        }
        for wrong in ["", "1", "1 2", "1 2 3 4", "1, b, 3", "1,,3"] {
            assert_eq!(parse_position(wrong), None, "{wrong}");
        }
    }
}
