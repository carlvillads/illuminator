//! The dialog for moving the crosshair to typed coordinates.

use gpui::*;
use illuminator_core::geometry::Point3D;

use crate::controls::{
    FocusNextField, FocusPreviousField, Input, InputEvent, InputState, SelectAll, h_flex, v_flex,
};
use crate::theme::ActiveTheme;
use crate::ui::parse_value;
use crate::viewer::Viewer;

pub struct PositionDialog {
    viewer: WeakEntity<Viewer>,
    inputs: [Entity<InputState>; 3],
    error: Option<&'static str>,
    _input_events: [Subscription; 3],
}

impl PositionDialog {
    pub fn new(
        current: Point3D,
        viewer: WeakEntity<Viewer>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let inputs = [current.x, current.y, current.z].map(|value| {
            cx.new(|cx| {
                let mut input = InputState::new(window, cx).default_value(format!("{value:.1}"));
                input.select_all(&SelectAll, window, cx); // typing replaces the old number
                input
            })
        });
        let input_events = inputs
            .each_ref()
            .map(|input| cx.subscribe_in(input, window, Self::on_input));
        Self {
            viewer,
            inputs,
            error: None,
            _input_events: input_events,
        }
    }

    fn on_input(
        &mut self,
        input: &Entity<InputState>,
        event: &InputEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        match event {
            InputEvent::PressEnter { .. } => self.go(cx),
            // three numbers pasted into one box go into all three
            InputEvent::Change => {
                if let Some(Point3D { x, y, z }) = parse_position(&input.read(cx).value()) {
                    for (input, value) in self.inputs.iter().zip([x, y, z]) {
                        input.update(cx, |input, cx| {
                            input.set_value(value.to_string(), window, cx)
                        });
                    }
                }
            }
            _ => {}
        }
    }

    /// Tab stays in the dialog instead of going on to the fields behind it
    fn move_focus(&mut self, steps: usize, window: &mut Window, cx: &mut Context<Self>) {
        cx.stop_propagation();
        let focused = self
            .inputs
            .iter()
            .position(|input| input.focus_handle(cx).is_focused(window))
            .unwrap_or(0);
        self.inputs[(focused + steps) % 3].update(cx, |input, cx| {
            input.focus_handle(cx).focus(window, cx);
            input.select_all(&SelectAll, window, cx);
        });
    }

    fn go(&mut self, cx: &mut Context<Self>) {
        let values = self
            .inputs
            .each_ref()
            .map(|input| parse_value(&input.read(cx).value()));
        let [Some(x), Some(y), Some(z)] = values else {
            self.error = Some("Type a number in each box");
            cx.notify();
            return;
        };
        let position = Point3D::new(x, y, z);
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
        self.inputs[0].focus_handle(cx)
    }
}

impl EventEmitter<DismissEvent> for PositionDialog {}

impl Render for PositionDialog {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = cx.theme();
        let boxes = ["X", "Y", "Z"]
            .into_iter()
            .zip(&self.inputs)
            .map(|(axis, input)| {
                h_flex()
                    .flex_1()
                    .gap_2()
                    .child(div().text_color(theme.muted_foreground).child(axis))
                    .child(Input::new(input).small())
            });
        v_flex()
            .capture_action(
                cx.listener(|form, _: &FocusNextField, window, cx| form.move_focus(1, window, cx)),
            )
            .capture_action(cx.listener(|form, _: &FocusPreviousField, window, cx| {
                form.move_focus(2, window, cx)
            }))
            .gap_2()
            .text_sm()
            .child(
                h_flex().gap_3().children(boxes), //.child(div().text_color(theme.muted_foreground).child("mm")),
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
