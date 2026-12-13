//! Progress bar.

use gpui::prelude::*;
use gpui::{App, Div, div, relative};

use crate::theme::ActiveTheme;

/// Full-width bar filled to `percent`.
pub fn progress_bar(percent: f32, cx: &App) -> Div {
    let color = cx.theme().progress_bar;
    div()
        .w_full()
        .h_1p5()
        .rounded_full()
        .overflow_hidden()
        .bg(color.opacity(0.2))
        .child(
            div()
                .h_full()
                .rounded_full()
                .bg(color)
                .w(relative(percent.clamp(0.0, 100.0) / 100.0)),
        )
}
