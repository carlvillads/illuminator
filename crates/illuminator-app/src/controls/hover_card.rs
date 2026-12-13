//! Hover card.

use gpui::prelude::*;
use gpui::{
    Anchor, AnyElement, App, Bounds, ElementId, Entity, Pixels, Point, Task, Window, anchored,
    canvas, deferred, div, point, px,
};
use std::cell::Cell;
use std::rc::Rc;
use std::time::Duration;

use super::ActiveTheme;

type ContentBuilder = Rc<dyn Fn(&mut Window, &mut App) -> AnyElement>;

const OPEN_DELAY: Duration = Duration::from_millis(600);
const CLOSE_DELAY: Duration = Duration::from_millis(300);
const TRIGGER_GAP: Pixels = px(4.0);
const WINDOW_MARGIN: Pixels = px(8.0);

#[derive(Default)]
struct HoverCardState {
    open: bool,
    trigger_hovered: bool,
    card_hovered: bool,
    trigger_bounds: Rc<Cell<Bounds<Pixels>>>,
    /// Opens or closes the card when its delay has passed
    pending_change: Option<Task<()>>,
}

#[derive(Clone, Copy)]
enum HoverTarget {
    Trigger,
    Card,
}

#[derive(IntoElement)]
pub struct HoverCard {
    id: ElementId,
    anchor: Anchor,
    trigger: Option<AnyElement>,
    content: Option<ContentBuilder>,
}

impl HoverCard {
    pub fn new(id: impl Into<ElementId>) -> Self {
        Self {
            id: id.into(),
            anchor: Anchor::TopLeft,
            trigger: None,
            content: None,
        }
    }

    /// The point of the card that is attached to the trigger
    pub fn anchor(mut self, anchor: Anchor) -> Self {
        self.anchor = anchor;
        self
    }

    pub fn trigger(mut self, trigger: impl IntoElement) -> Self {
        self.trigger = Some(trigger.into_any_element());
        self
    }

    pub fn content<E: IntoElement>(
        mut self,
        content: impl Fn(&mut Window, &mut App) -> E + 'static,
    ) -> Self {
        self.content = Some(Rc::new(move |window, cx| {
            content(window, cx).into_any_element()
        }));
        self
    }
}

fn attachment_point(anchor: Anchor, trigger: Bounds<Pixels>) -> Point<Pixels> {
    let center_x = trigger.left() + trigger.size.width / 2.0;
    let center_y = trigger.top() + trigger.size.height / 2.0;
    let gap = TRIGGER_GAP;
    match anchor {
        Anchor::TopLeft => point(trigger.left(), trigger.bottom() + gap),
        Anchor::TopRight => point(trigger.right(), trigger.bottom() + gap),
        Anchor::TopCenter => point(center_x, trigger.bottom() + gap),
        Anchor::BottomLeft => point(trigger.left(), trigger.top() - gap),
        Anchor::BottomRight => point(trigger.right(), trigger.top() - gap),
        Anchor::BottomCenter => point(center_x, trigger.top() - gap),
        Anchor::LeftCenter => point(trigger.right() + gap, center_y),
        Anchor::RightCenter => point(trigger.left() - gap, center_y),
    }
}

fn set_hovered(state: &Entity<HoverCardState>, target: HoverTarget, hovered: bool, cx: &mut App) {
    let shown = state.update(cx, |state, _| {
        match target {
            HoverTarget::Trigger => state.trigger_hovered = hovered,
            HoverTarget::Card => state.card_hovered = hovered,
        }
        state.trigger_hovered || state.card_hovered
    });
    let delay = if shown { OPEN_DELAY } else { CLOSE_DELAY };
    let task_state = state.clone();
    let task = cx.spawn(async move |cx| {
        cx.background_executor().timer(delay).await;
        task_state.update(cx, |state, cx| {
            state.open = shown;
            state.pending_change = None;
            cx.notify();
        });
    });
    state.update(cx, |state, _| {
        // No change is pending when the card already shows what the pointer asks for.
        state.pending_change = (state.open != shown).then_some(task);
    });
}

impl RenderOnce for HoverCard {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let state = window.use_keyed_state(self.id.clone(), cx, |_, _| HoverCardState::default());
        let (open, trigger_bounds) = {
            let state = state.read(cx);
            (state.open, Rc::clone(&state.trigger_bounds))
        };
        let card = match (&self.content, open) {
            (Some(content), true) => {
                let theme = cx.theme();
                let card = div()
                    .id("hover-card")
                    .occlude()
                    .p_3()
                    .rounded(theme.radius_lg)
                    .border_1()
                    .border_color(theme.border)
                    .bg(theme.popover)
                    .text_color(theme.popover_foreground)
                    .shadow_lg()
                    .on_hover({
                        let state = state.clone();
                        move |hovered, _, cx| set_hovered(&state, HoverTarget::Card, *hovered, cx)
                    })
                    .child(content(window, cx));
                let position = attachment_point(self.anchor, trigger_bounds.get());
                Some(deferred(
                    anchored()
                        .anchor(self.anchor)
                        .position(position)
                        .snap_to_window_with_margin(WINDOW_MARGIN)
                        .child(card),
                ))
            }
            _ => None,
        };
        div()
            .id(self.id)
            .relative()
            .on_hover({
                let state = state.clone();
                move |hovered, _, cx| set_hovered(&state, HoverTarget::Trigger, *hovered, cx)
            })
            .children(self.trigger)
            .child(
                canvas(
                    move |bounds, _, _| trigger_bounds.set(bounds),
                    |_, _, _, _| {},
                )
                .absolute()
                .size_full(),
            )
            .children(card)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use gpui::size;

    #[test]
    fn right_center_attaches_left_of_the_trigger_at_its_middle() {
        let trigger = Bounds::new(point(px(800.0), px(100.0)), size(px(200.0), px(30.0)));
        assert_eq!(
            attachment_point(Anchor::RightCenter, trigger),
            point(px(796.0), px(115.0))
        );
        assert_eq!(
            attachment_point(Anchor::TopLeft, trigger),
            point(px(800.0), px(134.0))
        );
    }
}
