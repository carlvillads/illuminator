//! Window frame and title bar.
//!
//! Different options based on platform!

use gpui::prelude::*;
use gpui::{
    AnyElement, App, Background, Bounds, BoxShadow, CursorStyle, Decorations, Edges, Entity, Hsla,
    MouseButton, Pixels, Point, ResizeEdge, Rgba, SharedString, Size, Tiling, TitlebarOptions,
    Window, WindowButton, WindowOptions, div, linear_color_stop, linear_gradient, point, px, svg,
};

use super::{ActiveTheme, h_flex};

pub const TITLE_BAR_HEIGHT: Pixels = px(34.0);

// Transparent margin around a client-decorated window.
// It holds the shadow and the outer part of the resize band
const SHADOW_MARGIN: Pixels = px(20.0);
const BORDER_WIDTH: Pixels = px(1.0);
// How far outside the border a press still resizes the window
const RESIZE_REACH_OUTSIDE: Pixels = px(10.0);
// How far inside the border a press resizes the window instead of reaching the content
const RESIZE_REACH_INSIDE: Pixels = px(4.0);
// Length along each edge measured from a corner that resizes diagonally
const RESIZE_CORNER_LENGTH: Pixels = px(16.0);

// Where macOS draws traffic lights
const TRAFFIC_LIGHT_POSITION: Point<Pixels> = point(px(9.0), px(9.0));
// Width the traffic lights occupy
const TRAFFIC_LIGHT_CLEARANCE: Pixels = px(80.0);
const TITLE_PADDING: Pixels = px(12.0);

const WINDOW_MINIMIZE_ICON: &str = "window/subtract--large.svg";
const WINDOW_MAXIMIZE_ICON: &str = "window/square--outline.svg";
const WINDOW_RESTORE_ICON: &str = "window/replicate.svg";
const WINDOW_CLOSE_ICON: &str = "window/close--large.svg";
#[cfg(test)]
pub const WINDOW_BUTTON_ICONS: &[&str] = &[
    WINDOW_MINIMIZE_ICON,
    WINDOW_MAXIMIZE_ICON,
    WINDOW_RESTORE_ICON,
    WINDOW_CLOSE_ICON,
];

pub fn window_options(title: impl Into<SharedString>) -> WindowOptions {
    let unified = cfg!(target_os = "macos");
    WindowOptions {
        titlebar: Some(TitlebarOptions {
            title: Some(title.into()),
            appears_transparent: unified,
            traffic_light_position: unified.then_some(TRAFFIC_LIGHT_POSITION),
        }),
        // The title bar moves the window itself so AppKit must neither drag from the title bar region or delay presses there to detect double clicks
        app_owns_titlebar_drag: unified,
        ..Default::default()
    }
}

pub fn draws_title_bar(window: &Window) -> bool {
    if cfg!(target_os = "macos") {
        return true;
    }
    cfg!(any(target_os = "linux", target_os = "freebsd"))
        && matches!(window.window_decorations(), Decorations::Client { .. })
}

pub fn title_bar_height(window: &Window) -> Pixels {
    if draws_title_bar(window) {
        TITLE_BAR_HEIGHT
    } else {
        px(0.0)
    }
}

/// Distance from each edge of the window to its content
pub fn content_insets(window: &Window) -> Edges<Pixels> {
    match window.window_decorations() {
        Decorations::Server => Edges::default(),
        Decorations::Client { tiling } => frame_insets(tiling).map(|inset| {
            if *inset > px(0.0) {
                *inset + BORDER_WIDTH
            } else {
                px(0.0)
            }
        }),
    }
}

/// Distance from each edge of the window to the outside of the border
fn frame_insets(tiling: Tiling) -> Edges<Pixels> {
    let margin = |tiled: bool| if tiled { px(0.0) } else { SHADOW_MARGIN };
    Edges {
        top: margin(tiling.top),
        right: margin(tiling.right),
        bottom: margin(tiling.bottom),
        left: margin(tiling.left),
    }
}

/// Wraps the root element of a window. Draws the border, shadow and resize edges of a client-decorated window.
/// Elsewhere it will only pass the content through
#[derive(IntoElement)]
pub struct WindowFrame {
    content: AnyElement,
}

impl WindowFrame {
    pub fn new(content: impl IntoElement) -> Self {
        Self {
            content: content.into_any_element(),
        }
    }
}

impl RenderOnce for WindowFrame {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        // Keep one element id whatever the decorations, so element state survives a change of decorations at run time.
        let frame = div().id("window-frame").size_full();
        let Decorations::Client { tiling } = window.window_decorations() else {
            return frame.child(self.content);
        };
        // The inset stays constant even while every side is tiled
        window.set_client_inset(SHADOW_MARGIN);
        let insets = frame_insets(tiling);
        let window_size = window.window_bounds().get_bounds().size;
        let zones = if window.is_resizable() {
            resize_zones(window_size, insets, tiling)
        } else {
            Vec::new()
        };
        let shadow_opacity = if window.is_window_active() { 1.0 } else { 0.6 };
        let surface = div()
            .size_full()
            .overflow_hidden()
            .border_color(cx.theme().window_border)
            .when(!tiling.top, |surface| surface.border_t(BORDER_WIDTH))
            .when(!tiling.right, |surface| surface.border_r(BORDER_WIDTH))
            .when(!tiling.bottom, |surface| surface.border_b(BORDER_WIDTH))
            .when(!tiling.left, |surface| surface.border_l(BORDER_WIDTH))
            .when(!tiling.is_tiled(), |surface| {
                surface.shadow(frame_shadow(shadow_opacity))
            })
            .child(self.content);
        let press_zones = zones.clone();
        frame
            .relative()
            .bg(gpui::transparent_black())
            .pt(insets.top)
            .pr(insets.right)
            .pb(insets.bottom)
            .pl(insets.left)
            .on_mouse_down(MouseButton::Left, move |event, window, _| {
                if let Some(edge) = resize_edge_at(&press_zones, event.position) {
                    window.start_window_resize(edge);
                }
            })
            .child(surface)
            // Drawn after the content, so their cursors take precedence.
            // they do not intercept presses which reach the frame's handler (above)
            .children(zones.into_iter().map(|(edge, bounds)| {
                div()
                    .absolute()
                    .left(bounds.origin.x)
                    .top(bounds.origin.y)
                    .w(bounds.size.width)
                    .h(bounds.size.height)
                    .cursor(resize_cursor(edge))
            }))
    }
}

fn frame_shadow(opacity: f32) -> Vec<BoxShadow> {
    let color = gpui::black().opacity(0.18 * opacity);
    vec![
        BoxShadow {
            color,
            offset: point(px(0.0), px(2.0)),
            blur_radius: px(10.0),
            spread_radius: px(-1.0),
            inset: false,
        },
        BoxShadow {
            color,
            offset: point(px(0.0), px(1.0)),
            blur_radius: px(3.0),
            spread_radius: px(0.0),
            inset: false,
        },
    ]
}

/// The regions where a press resizes the window.
/// Corner regions come after edge regions and take precedence where they overlap
fn resize_zones(
    window_size: Size<Pixels>,
    insets: Edges<Pixels>,
    tiling: Tiling,
) -> Vec<(ResizeEdge, Bounds<Pixels>)> {
    let left = insets.left;
    let top = insets.top;
    let right = window_size.width - insets.right;
    let bottom = window_size.height - insets.bottom;
    let (outside, inside, corner) = (
        RESIZE_REACH_OUTSIDE,
        RESIZE_REACH_INSIDE,
        RESIZE_CORNER_LENGTH,
    );
    // Two opposite corners in either order
    let rectangle = |x0: Pixels, y0: Pixels, x1: Pixels, y1: Pixels| {
        Bounds::from_corners(point(x0.min(x1), y0.min(y1)), point(x0.max(x1), y0.max(y1)))
    };
    let mut zones = Vec::new();
    if !tiling.top {
        zones.push((
            ResizeEdge::Top,
            rectangle(left - outside, top - outside, right + outside, top + inside),
        ));
    }
    if !tiling.bottom {
        zones.push((
            ResizeEdge::Bottom,
            rectangle(
                left - outside,
                bottom - inside,
                right + outside,
                bottom + outside,
            ),
        ));
    }
    if !tiling.left {
        zones.push((
            ResizeEdge::Left,
            rectangle(
                left - outside,
                top - outside,
                left + inside,
                bottom + outside,
            ),
        ));
    }
    if !tiling.right {
        zones.push((
            ResizeEdge::Right,
            rectangle(
                right - inside,
                top - outside,
                right + outside,
                bottom + outside,
            ),
        ));
    }
    // Each corner is the union of a horizontal and a vertical strip along its two edges
    let mut push_corner =
        |edge: ResizeEdge, x_outer: Pixels, y_outer: Pixels, x_sign: f32, y_sign: f32| {
            let x_band = x_outer - outside * x_sign;
            let y_band = y_outer - outside * y_sign;
            zones.push((
                edge,
                rectangle(
                    x_band,
                    y_band,
                    x_outer + corner * x_sign,
                    y_outer + inside * y_sign,
                ),
            ));
            zones.push((
                edge,
                rectangle(
                    x_band,
                    y_band,
                    x_outer + inside * x_sign,
                    y_outer + corner * y_sign,
                ),
            ));
        };
    if !tiling.top && !tiling.left {
        push_corner(ResizeEdge::TopLeft, left, top, 1.0, 1.0);
    }
    if !tiling.top && !tiling.right {
        push_corner(ResizeEdge::TopRight, right, top, -1.0, 1.0);
    }
    if !tiling.bottom && !tiling.left {
        push_corner(ResizeEdge::BottomLeft, left, bottom, 1.0, -1.0);
    }
    if !tiling.bottom && !tiling.right {
        push_corner(ResizeEdge::BottomRight, right, bottom, -1.0, -1.0);
    }
    zones
}

fn resize_edge_at(
    zones: &[(ResizeEdge, Bounds<Pixels>)],
    position: Point<Pixels>,
) -> Option<ResizeEdge> {
    zones
        .iter()
        .rev()
        .find(|(_, bounds)| bounds.contains(&position))
        .map(|(edge, _)| *edge)
}

fn resize_cursor(edge: ResizeEdge) -> CursorStyle {
    match edge {
        ResizeEdge::Top | ResizeEdge::Bottom => CursorStyle::ResizeUpDown,
        ResizeEdge::Left | ResizeEdge::Right => CursorStyle::ResizeLeftRight,
        ResizeEdge::TopLeft | ResizeEdge::BottomRight => CursorStyle::ResizeUpLeftDownRight,
        ResizeEdge::TopRight | ResizeEdge::BottomLeft => CursorStyle::ResizeUpRightDownLeft,
    }
}

/// Whether a press on the title bar should move the window once the pointer moves
#[derive(Default)]
struct PendingMove(bool);

#[derive(IntoElement, Default)]
pub struct TitleBar {
    children: Vec<AnyElement>,
}

impl TitleBar {
    pub fn new() -> Self {
        Self::default()
    }
}

impl ParentElement for TitleBar {
    fn extend(&mut self, elements: impl IntoIterator<Item = AnyElement>) {
        self.children.extend(elements);
    }
}

impl RenderOnce for TitleBar {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let pending_move =
            window.use_keyed_state("title-bar-pending-move", cx, |_, _| PendingMove::default());
        let client_decorated = matches!(window.window_decorations(), Decorations::Client { .. });
        let (left_buttons, right_buttons) = if client_decorated {
            window_button_layout(cx)
        } else {
            (Vec::new(), Vec::new())
        };
        let title_padding_left = if cfg!(target_os = "macos") && !window.is_fullscreen() {
            TRAFFIC_LIGHT_CLEARANCE
        } else if left_buttons.is_empty() {
            TITLE_PADDING
        } else {
            px(0.0)
        };
        let theme = cx.theme();
        h_flex()
            .id("title-bar")
            .flex_shrink_0()
            .w_full()
            .h(TITLE_BAR_HEIGHT)
            .border_b_1()
            .border_color(theme.title_bar_border)
            .bg(title_bar_background(theme.title_bar, theme.background))
            .on_mouse_down(MouseButton::Left, set_pending_move(&pending_move, true))
            .on_mouse_up(MouseButton::Left, set_pending_move(&pending_move, false))
            .on_mouse_down_out(set_pending_move(&pending_move, false))
            .on_mouse_move({
                let pending_move = pending_move.clone();
                move |_, window, cx| {
                    if pending_move.read(cx).0 {
                        pending_move.update(cx, |pending, _| pending.0 = false);
                        window.start_window_move();
                    }
                }
            })
            .on_click(|event, window, _| {
                if event.click_count() != 2 {
                    return;
                }
                if cfg!(target_os = "macos") {
                    // Follows system setting
                    window.titlebar_double_click();
                } else {
                    window.zoom_window();
                }
            })
            .when(
                client_decorated && window.window_controls().window_menu,
                |bar| {
                    bar.on_mouse_down(MouseButton::Right, |event, window, _| {
                        window.show_window_menu(event.position);
                    })
                },
            )
            .children(
                left_buttons
                    .into_iter()
                    .map(|button| window_button(button, window, cx)),
            )
            .child(
                h_flex()
                    .flex_1()
                    .min_w_0()
                    .h_full()
                    .pl(title_padding_left)
                    .pr(TITLE_PADDING)
                    .overflow_hidden()
                    .children(self.children),
            )
            .children(
                right_buttons
                    .into_iter()
                    .map(|button| window_button(button, window, cx)),
            )
    }
}

fn set_pending_move<E>(
    pending_move: &Entity<PendingMove>,
    pending: bool,
) -> impl Fn(&E, &mut Window, &mut App) + 'static {
    let pending_move = pending_move.clone();
    move |_, _, cx| pending_move.update(cx, |state, _| state.0 = pending)
}

fn title_bar_background(title_bar: Hsla, background: Hsla) -> Background {
    let (upper, lower) = (title_bar.to_rgb(), background.to_rgb());
    let mix = |a: f32, b: f32| a * 0.55 + b * 0.45;
    let top = Hsla::from(Rgba {
        r: mix(upper.r, lower.r),
        g: mix(upper.g, lower.g),
        b: mix(upper.b, lower.b),
        a: mix(upper.a, lower.a),
    });
    linear_gradient(
        180.0,
        linear_color_stop(top, 0.0),
        linear_color_stop(title_bar, 1.0),
    )
}

/// The buttons left and right of the title as the desktop environemtn arranges them
#[cfg(any(target_os = "linux", target_os = "freebsd"))]
fn window_button_layout(cx: &App) -> (Vec<WindowButton>, Vec<WindowButton>) {
    let layout = cx
        .button_layout()
        .unwrap_or_else(gpui::WindowButtonLayout::linux_default);
    let side = |buttons: &[Option<WindowButton>]| buttons.iter().flatten().copied().collect();
    (side(&layout.left), side(&layout.right))
}

#[cfg(not(any(target_os = "linux", target_os = "freebsd")))]
fn window_button_layout(_: &App) -> (Vec<WindowButton>, Vec<WindowButton>) {
    (Vec::new(), Vec::new())
}

fn window_button(button: WindowButton, window: &Window, cx: &App) -> AnyElement {
    let supported = window.window_controls();
    let shown = match button {
        WindowButton::Minimize => supported.minimize,
        WindowButton::Maximize => supported.maximize,
        WindowButton::Close => true,
    };
    if !shown {
        return div().into_any_element();
    }
    let theme = cx.theme();
    let (icon, hover_background, hover_foreground) = match button {
        WindowButton::Minimize => (
            WINDOW_MINIMIZE_ICON,
            theme.secondary_hover,
            theme.foreground,
        ),
        WindowButton::Maximize if window.is_maximized() => {
            (WINDOW_RESTORE_ICON, theme.secondary_hover, theme.foreground)
        }
        WindowButton::Maximize => (
            WINDOW_MAXIMIZE_ICON,
            theme.secondary_hover,
            theme.foreground,
        ),
        WindowButton::Close => (WINDOW_CLOSE_ICON, theme.danger, gpui::white()),
    };
    let foreground = theme.foreground;
    div()
        .id(button.id())
        .group(button.id())
        .flex()
        .flex_shrink_0()
        .items_center()
        .justify_center()
        .w(TITLE_BAR_HEIGHT + px(6.0))
        .h_full()
        .hover(move |style| style.bg(hover_background))
        // A press on a button musnt move the window or count toward a double click
        .on_mouse_down(MouseButton::Left, |_, window, cx| {
            window.prevent_default();
            cx.stop_propagation();
        })
        .on_click(move |_, window, cx| {
            cx.stop_propagation();
            match button {
                WindowButton::Minimize => window.minimize_window(),
                WindowButton::Maximize => window.zoom_window(),
                WindowButton::Close => window.remove_window(),
            }
        })
        .child(
            svg()
                .path(icon)
                .size(px(16.0))
                .text_color(foreground)
                .group_hover(button.id(), move |style| style.text_color(hover_foreground)),
        )
        .into_any_element()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn untiled_zones() -> Vec<(ResizeEdge, Bounds<Pixels>)> {
        let size = Size::new(px(400.0), px(300.0));
        resize_zones(size, frame_insets(Tiling::default()), Tiling::default())
    }

    #[test]
    fn presses_near_the_border_resize_and_presses_inside_do_not() {
        let zones = untiled_zones();
        let at = |x: f32, y: f32| resize_edge_at(&zones, point(px(x), px(y)));
        assert_eq!(at(200.0, 15.0), Some(ResizeEdge::Top));
        assert_eq!(at(200.0, 23.0), Some(ResizeEdge::Top));
        assert_eq!(at(200.0, 30.0), None);
        assert_eq!(at(200.0, 5.0), None, "beyond the outer reach");
        assert_eq!(at(382.0, 150.0), Some(ResizeEdge::Right));
        assert_eq!(at(200.0, 284.0), Some(ResizeEdge::Bottom));
        assert_eq!(at(14.0, 150.0), Some(ResizeEdge::Left));
    }

    #[test]
    fn corners_extend_along_both_edges() {
        let zones = untiled_zones();
        let at = |x: f32, y: f32| resize_edge_at(&zones, point(px(x), px(y)));
        assert_eq!(at(18.0, 18.0), Some(ResizeEdge::TopLeft));
        assert_eq!(
            at(30.0, 18.0),
            Some(ResizeEdge::TopLeft),
            "along the top edge"
        );
        assert_eq!(
            at(18.0, 30.0),
            Some(ResizeEdge::TopLeft),
            "along the left edge"
        );
        assert_eq!(at(50.0, 18.0), Some(ResizeEdge::Top));
        assert_eq!(at(382.0, 282.0), Some(ResizeEdge::BottomRight));
        assert_eq!(at(370.0, 282.0), Some(ResizeEdge::BottomRight));
    }

    #[test]
    fn tiled_sides_have_no_margin_and_do_not_resize() {
        let tiling = Tiling {
            left: true,
            top: true,
            ..Tiling::default()
        };
        let insets = frame_insets(tiling);
        assert_eq!((insets.left, insets.top), (px(0.0), px(0.0)));
        assert_eq!(insets.right, SHADOW_MARGIN);
        let zones = resize_zones(Size::new(px(400.0), px(300.0)), insets, tiling);
        assert!(zones.iter().all(|(edge, _)| matches!(
            edge,
            ResizeEdge::Right | ResizeEdge::Bottom | ResizeEdge::BottomRight
        )));
    }
}
