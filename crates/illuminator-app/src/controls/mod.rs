//! Interface controls.

mod button;
mod checkbox;
mod dialog;
mod hover_card;
mod input;
mod line_chart;
mod popup_menu;
mod progress;
mod slider;
mod status_bar;
mod tooltip;
pub mod window_frame;

use gpui::{Div, SharedString, Styled, div};

pub use button::Button;
pub use checkbox::Checkbox;
pub use dialog::DialogLayer;
pub use hover_card::HoverCard;
pub use input::{
    CopySelection, CutSelection, FocusNextField, FocusPreviousField, Input, InputEvent, InputState,
    PasteClipboard, SelectAll,
};
pub use line_chart::LineChart;
pub use popup_menu::{PopupMenu, PopupMenuItem};
pub use progress::progress_bar;
pub use slider::{Slider, SliderEvent, SliderState};
pub use status_bar::StatusBar;
pub use tooltip::Tooltip;
pub use window_frame::{TitleBar, WindowFrame};

/// Row with children centred on the cross axis.
pub fn h_flex() -> Div {
    div().flex().flex_row().items_center()
}

/// A column whose children stretch across the cross axis.
pub fn v_flex() -> Div {
    div().flex().flex_col()
}

// these must be served by the applications `AssetSource`
pub const CHECKMARK_ICON: &str = "carbon/checkmark.svg";
pub const CARET_DOWN_ICON: &str = "carbon/caret--down.svg";

/// Icon file served by `AssetSource`
pub trait IconPath: Copy {
    fn path(self) -> SharedString;
}

pub fn initialize(cx: &mut gpui::App) {
    dialog::bind_keys(cx);
    input::bind_keys(cx);
}
