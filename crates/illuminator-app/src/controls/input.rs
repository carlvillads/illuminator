//! Single-line text fields.
//!
//! Adapted from `gpui/examples/input.rs`.

use gpui::prelude::*;
use gpui::{
    App, Bounds, ClipboardItem, ContentMask, Context, CursorStyle, ElementId, ElementInputHandler,
    Entity, EntityInputHandler, EventEmitter, FocusHandle, Focusable, GlobalElementId, KeyBinding,
    LayoutId, MouseButton, MouseDownEvent, MouseMoveEvent, MouseUpEvent, PaintQuad, Pixels, Point,
    ShapedLine, SharedString, Style, Subscription, TextRun, UTF16Selection, UnderlineStyle, Window,
    actions, fill, point, px, relative, rems, size,
};
use std::ops::Range;
use unicode_segmentation::UnicodeSegmentation;

use crate::theme::ActiveTheme;

use super::h_flex;

pub const INPUT_CONTEXT: &str = "Input";

actions!(
    input,
    [
        /// Deletes the selection or the character before the caret
        Backspace,
        /// Deletes the selection or the character after the caret
        Delete,
        /// Deletes from the start of the word before the caret to the caret
        DeleteWordLeft,
        /// Deletes from the start of the text to the caret
        DeleteToStart,
        MoveLeft,
        MoveRight,
        MoveWordLeft,
        MoveWordRight,
        MoveToStart,
        MoveToEnd,
        SelectLeft,
        SelectRight,
        SelectWordLeft,
        SelectWordRight,
        SelectToStart,
        SelectToEnd,
        SelectAll,
        CopySelection,
        CutSelection,
        PasteClipboard,
        /// Reports [`InputEvent::PressEnter`]
        Confirm,
        /// Reports [`InputEvent::PressEnter`] with the secondary modifier
        ConfirmSecondary,
        FocusNextField,
        FocusPreviousField,
        ShowCharacterPalette,
    ]
);

/// `cmd-` on macOS and `ctrl-` elsewhere
macro_rules! secondary {
    ($key:literal) => {
        if cfg!(target_os = "macos") {
            concat!("cmd-", $key)
        } else {
            concat!("ctrl-", $key)
        }
    };
}

/// `alt-` on macOS and `ctrl-` elsewhere.
macro_rules! by_word {
    ($key:literal) => {
        if cfg!(target_os = "macos") {
            concat!("alt-", $key)
        } else {
            concat!("ctrl-", $key)
        }
    };
}

pub(super) fn bind_keys(cx: &mut App) {
    let context = Some(INPUT_CONTEXT);
    let mut bindings = vec![
        KeyBinding::new("backspace", Backspace, context),
        KeyBinding::new("shift-backspace", Backspace, context),
        KeyBinding::new("delete", Delete, context),
        KeyBinding::new(by_word!("backspace"), DeleteWordLeft, context),
        KeyBinding::new("left", MoveLeft, context),
        KeyBinding::new("right", MoveRight, context),
        KeyBinding::new(by_word!("left"), MoveWordLeft, context),
        KeyBinding::new(by_word!("right"), MoveWordRight, context),
        KeyBinding::new("home", MoveToStart, context),
        KeyBinding::new("end", MoveToEnd, context),
        KeyBinding::new("up", MoveToStart, context),
        KeyBinding::new("down", MoveToEnd, context),
        KeyBinding::new("shift-left", SelectLeft, context),
        KeyBinding::new("shift-right", SelectRight, context),
        KeyBinding::new(by_word!("shift-left"), SelectWordLeft, context),
        KeyBinding::new(by_word!("shift-right"), SelectWordRight, context),
        KeyBinding::new("shift-home", SelectToStart, context),
        KeyBinding::new("shift-end", SelectToEnd, context),
        KeyBinding::new("shift-up", SelectToStart, context),
        KeyBinding::new("shift-down", SelectToEnd, context),
        KeyBinding::new(secondary!("a"), SelectAll, context),
        KeyBinding::new(secondary!("c"), CopySelection, context),
        KeyBinding::new(secondary!("x"), CutSelection, context),
        KeyBinding::new(secondary!("v"), PasteClipboard, context),
        KeyBinding::new("enter", Confirm, context),
        KeyBinding::new(secondary!("enter"), ConfirmSecondary, context),
        KeyBinding::new("tab", FocusNextField, context),
        KeyBinding::new("shift-tab", FocusPreviousField, context),
    ];
    if cfg!(target_os = "macos") {
        bindings.extend([
            KeyBinding::new("cmd-backspace", DeleteToStart, context),
            KeyBinding::new("cmd-left", MoveToStart, context),
            KeyBinding::new("cmd-right", MoveToEnd, context),
            KeyBinding::new("cmd-shift-left", SelectToStart, context),
            KeyBinding::new("cmd-shift-right", SelectToEnd, context),
            KeyBinding::new("ctrl-cmd-space", ShowCharacterPalette, context),
        ]);
    }
    cx.bind_keys(bindings);
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum InputEvent {
    /// The user changed the text. Not reported for [`InputState::set_value`].
    Change,
    PressEnter {
        secondary: bool,
    },
    Focus,
    Blur,
}

/// The text and selection of one field.
pub struct InputState {
    focus_handle: FocusHandle,
    text: SharedString,
    /// Byte offsets into `text`
    selected_range: Range<usize>,
    /// Whether the caret is at the start of `selected_range`
    selection_reversed: bool,
    /// Text an input method is composing.
    marked_range: Option<Range<usize>>,
    last_layout: Option<ShapedLine>,
    last_bounds: Option<Bounds<Pixels>>,
    /// How far the text is scrolled left to keep the caret visible.
    scroll_offset: Pixels,
    /// Whether the left button went down in the field and is still down.
    selecting: bool,
    _focus_changes: [Subscription; 2],
}

impl EventEmitter<InputEvent> for InputState {}

impl Focusable for InputState {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.focus_handle.clone()
    }
}

impl InputState {
    pub fn new(window: &mut Window, cx: &mut Context<Self>) -> Self {
        let focus_handle = cx.focus_handle().tab_stop(true);
        let focus_changes = [
            cx.on_focus(&focus_handle, window, |_, _, cx| cx.emit(InputEvent::Focus)),
            cx.on_blur(&focus_handle, window, |state, _, cx| {
                state.selecting = false;
                cx.emit(InputEvent::Blur);
                cx.notify();
            }),
        ];
        Self {
            focus_handle,
            text: SharedString::default(),
            selected_range: 0..0,
            selection_reversed: false,
            marked_range: None,
            last_layout: None,
            last_bounds: None,
            scroll_offset: px(0.0),
            selecting: false,
            _focus_changes: focus_changes,
        }
    }

    /// Sets the initial text with the caret at its end.
    pub fn default_value(mut self, text: impl Into<SharedString>) -> Self {
        self.text = text.into();
        self.selected_range = self.text.len()..self.text.len();
        self
    }

    pub fn value(&self) -> SharedString {
        self.text.clone()
    }

    /// Replaces the text and puts the caret at its end, without reporting [`InputEvent::Change`].
    pub fn set_value(
        &mut self,
        text: impl Into<SharedString>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.text = text.into();
        self.selected_range = self.text.len()..self.text.len();
        self.selection_reversed = false;
        self.marked_range = None;
        window.notify_text_input_changed(&self.focus_handle);
        cx.notify();
    }

    /// Shows `text` unless the user is typing in the field
    pub fn show(&mut self, text: String, window: &mut Window, cx: &mut Context<Self>) {
        if !self.focus_handle.is_focused(window) && self.text != text {
            self.set_value(text, window, cx);
        }
    }

    fn cursor_offset(&self) -> usize {
        if self.selection_reversed {
            self.selected_range.start
        } else {
            self.selected_range.end
        }
    }

    fn move_to(&mut self, offset: usize, window: &mut Window, cx: &mut Context<Self>) {
        self.selected_range = offset..offset;
        self.selection_reversed = false;
        window.notify_text_selection_changed(&self.focus_handle);
        cx.notify();
    }

    /// Moves the caret to `offset` and keeps the other end of the selection where it is
    fn select_to(&mut self, offset: usize, window: &mut Window, cx: &mut Context<Self>) {
        if self.selection_reversed {
            self.selected_range.start = offset;
        } else {
            self.selected_range.end = offset;
        }
        if self.selected_range.end < self.selected_range.start {
            self.selection_reversed = !self.selection_reversed;
            self.selected_range = self.selected_range.end..self.selected_range.start;
        }
        window.notify_text_selection_changed(&self.focus_handle);
        cx.notify();
    }

    fn previous_boundary(&self, offset: usize) -> usize {
        self.text
            .grapheme_indices(true)
            .rev()
            .find_map(|(index, _)| (index < offset).then_some(index))
            .unwrap_or(0)
    }

    fn next_boundary(&self, offset: usize) -> usize {
        self.text
            .grapheme_indices(true)
            .find_map(|(index, _)| (index > offset).then_some(index))
            .unwrap_or(self.text.len())
    }

    fn backspace(&mut self, _: &Backspace, window: &mut Window, cx: &mut Context<Self>) {
        if self.selected_range.is_empty() {
            self.select_to(self.previous_boundary(self.cursor_offset()), window, cx);
        }
        self.replace_text_in_range(None, "", window, cx);
    }

    fn delete(&mut self, _: &Delete, window: &mut Window, cx: &mut Context<Self>) {
        if self.selected_range.is_empty() {
            self.select_to(self.next_boundary(self.cursor_offset()), window, cx);
        }
        self.replace_text_in_range(None, "", window, cx);
    }

    fn delete_word_left(
        &mut self,
        _: &DeleteWordLeft,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.selected_range.is_empty() {
            self.select_to(
                word_start_before(&self.text, self.cursor_offset()),
                window,
                cx,
            );
        }
        self.replace_text_in_range(None, "", window, cx);
    }

    fn delete_to_start(&mut self, _: &DeleteToStart, window: &mut Window, cx: &mut Context<Self>) {
        if self.selected_range.is_empty() {
            self.select_to(0, window, cx);
        }
        self.replace_text_in_range(None, "", window, cx);
    }

    fn move_left(&mut self, _: &MoveLeft, window: &mut Window, cx: &mut Context<Self>) {
        let offset = if self.selected_range.is_empty() {
            self.previous_boundary(self.cursor_offset())
        } else {
            self.selected_range.start
        };
        self.move_to(offset, window, cx);
    }

    fn move_right(&mut self, _: &MoveRight, window: &mut Window, cx: &mut Context<Self>) {
        let offset = if self.selected_range.is_empty() {
            self.next_boundary(self.cursor_offset())
        } else {
            self.selected_range.end
        };
        self.move_to(offset, window, cx);
    }

    fn move_word_left(&mut self, _: &MoveWordLeft, window: &mut Window, cx: &mut Context<Self>) {
        self.move_to(
            word_start_before(&self.text, self.cursor_offset()),
            window,
            cx,
        );
    }

    fn move_word_right(&mut self, _: &MoveWordRight, window: &mut Window, cx: &mut Context<Self>) {
        self.move_to(word_end_after(&self.text, self.cursor_offset()), window, cx);
    }

    fn move_to_start(&mut self, _: &MoveToStart, window: &mut Window, cx: &mut Context<Self>) {
        self.move_to(0, window, cx);
    }

    fn move_to_end(&mut self, _: &MoveToEnd, window: &mut Window, cx: &mut Context<Self>) {
        self.move_to(self.text.len(), window, cx);
    }

    fn select_left(&mut self, _: &SelectLeft, window: &mut Window, cx: &mut Context<Self>) {
        self.select_to(self.previous_boundary(self.cursor_offset()), window, cx);
    }

    fn select_right(&mut self, _: &SelectRight, window: &mut Window, cx: &mut Context<Self>) {
        self.select_to(self.next_boundary(self.cursor_offset()), window, cx);
    }

    fn select_word_left(
        &mut self,
        _: &SelectWordLeft,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.select_to(
            word_start_before(&self.text, self.cursor_offset()),
            window,
            cx,
        );
    }

    fn select_word_right(
        &mut self,
        _: &SelectWordRight,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.select_to(word_end_after(&self.text, self.cursor_offset()), window, cx);
    }

    fn select_to_start(&mut self, _: &SelectToStart, window: &mut Window, cx: &mut Context<Self>) {
        self.select_to(0, window, cx);
    }

    fn select_to_end(&mut self, _: &SelectToEnd, window: &mut Window, cx: &mut Context<Self>) {
        self.select_to(self.text.len(), window, cx);
    }

    pub fn select_all(&mut self, _: &SelectAll, window: &mut Window, cx: &mut Context<Self>) {
        self.move_to(0, window, cx);
        self.select_to(self.text.len(), window, cx);
    }

    fn copy_selection(&mut self, _: &CopySelection, _: &mut Window, cx: &mut Context<Self>) {
        if !self.selected_range.is_empty() {
            let selected = self.text[self.selected_range.clone()].to_string();
            cx.write_to_clipboard(ClipboardItem::new_string(selected));
        }
    }

    fn cut_selection(&mut self, _: &CutSelection, window: &mut Window, cx: &mut Context<Self>) {
        if !self.selected_range.is_empty() {
            let selected = self.text[self.selected_range.clone()].to_string();
            cx.write_to_clipboard(ClipboardItem::new_string(selected));
            self.replace_text_in_range(None, "", window, cx);
        }
    }

    fn paste_clipboard(&mut self, _: &PasteClipboard, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(text) = cx.read_from_clipboard().and_then(|item| item.text()) {
            self.replace_text_in_range(None, &text.replace('\n', " "), window, cx);
        }
    }

    fn confirm(&mut self, _: &Confirm, _: &mut Window, cx: &mut Context<Self>) {
        cx.emit(InputEvent::PressEnter { secondary: false });
    }

    fn confirm_secondary(&mut self, _: &ConfirmSecondary, _: &mut Window, cx: &mut Context<Self>) {
        cx.emit(InputEvent::PressEnter { secondary: true });
    }

    fn focus_next_field(
        &mut self,
        _: &FocusNextField,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        window.focus_next(cx);
    }

    fn focus_previous_field(
        &mut self,
        _: &FocusPreviousField,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        window.focus_prev(cx);
    }

    fn show_character_palette(
        &mut self,
        _: &ShowCharacterPalette,
        window: &mut Window,
        _: &mut Context<Self>,
    ) {
        window.show_character_palette();
    }

    fn on_mouse_down(
        &mut self,
        event: &MouseDownEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.focus_handle.focus(window, cx);
        if event.click_count >= 2 {
            self.select_all(&SelectAll, window, cx);
            return;
        }
        self.selecting = true;
        let offset = self.index_for_position(event.position);
        if event.modifiers.shift {
            self.select_to(offset, window, cx);
        } else {
            self.move_to(offset, window, cx);
        }
    }

    fn on_mouse_up(&mut self, _: &MouseUpEvent, _: &mut Window, _: &mut Context<Self>) {
        self.selecting = false;
    }

    fn on_mouse_move(
        &mut self,
        event: &MouseMoveEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.selecting {
            self.select_to(self.index_for_position(event.position), window, cx);
        }
    }

    fn index_for_position(&self, position: Point<Pixels>) -> usize {
        let (Some(bounds), Some(line)) = (self.last_bounds, self.last_layout.as_ref()) else {
            return 0;
        };
        if self.text.is_empty() || position.y < bounds.top() {
            return 0;
        }
        if position.y > bounds.bottom() {
            return self.text.len();
        }
        line.closest_index_for_x(position.x - bounds.left() + self.scroll_offset)
    }

    fn offset_from_utf16(&self, offset: usize) -> usize {
        let mut utf8_offset = 0;
        let mut utf16_count = 0;
        for character in self.text.chars() {
            if utf16_count >= offset {
                break;
            }
            utf16_count += character.len_utf16();
            utf8_offset += character.len_utf8();
        }
        utf8_offset
    }

    fn offset_to_utf16(&self, offset: usize) -> usize {
        let mut utf16_offset = 0;
        let mut utf8_count = 0;
        for character in self.text.chars() {
            if utf8_count >= offset {
                break;
            }
            utf8_count += character.len_utf8();
            utf16_offset += character.len_utf16();
        }
        utf16_offset
    }

    fn range_to_utf16(&self, range: &Range<usize>) -> Range<usize> {
        self.offset_to_utf16(range.start)..self.offset_to_utf16(range.end)
    }

    fn range_from_utf16(&self, range: &Range<usize>) -> Range<usize> {
        self.offset_from_utf16(range.start)..self.offset_from_utf16(range.end)
    }
}

fn is_word_character(character: char) -> bool {
    character.is_alphanumeric() || character == '_'
}

/// Start of the word that ends at or before `offset` after skipping separators.
fn word_start_before(text: &str, offset: usize) -> usize {
    let mut start = offset;
    let mut in_word = false;
    for (index, character) in text[..offset].char_indices().rev() {
        if is_word_character(character) {
            in_word = true;
        } else if in_word {
            break;
        }
        start = index;
    }
    start
}

/// End of the word that starts at or after `offset`, after skipping separators.
fn word_end_after(text: &str, offset: usize) -> usize {
    let mut end = offset;
    let mut in_word = false;
    for (index, character) in text[offset..].char_indices() {
        if is_word_character(character) {
            in_word = true;
        } else if in_word {
            break;
        }
        end = offset + index + character.len_utf8();
    }
    end
}

impl EntityInputHandler for InputState {
    fn text_for_range(
        &mut self,
        range_utf16: Range<usize>,
        actual_range: &mut Option<Range<usize>>,
        _: &mut Window,
        _: &mut Context<Self>,
    ) -> Option<String> {
        let range = self.range_from_utf16(&range_utf16);
        actual_range.replace(self.range_to_utf16(&range));
        Some(self.text[range].to_string())
    }

    fn selected_text_range(
        &mut self,
        _ignore_disabled_input: bool,
        _: &mut Window,
        _: &mut Context<Self>,
    ) -> Option<UTF16Selection> {
        Some(UTF16Selection {
            range: self.range_to_utf16(&self.selected_range),
            reversed: self.selection_reversed,
        })
    }

    fn set_selected_text_range(
        &mut self,
        range_utf16: Range<usize>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.selected_range = self.range_from_utf16(&range_utf16);
        self.selection_reversed = false;
        window.notify_text_selection_changed(&self.focus_handle);
        cx.notify();
    }

    fn text_length_utf16(&mut self, _: &mut Window, _: &mut Context<Self>) -> Option<usize> {
        Some(self.text.encode_utf16().count())
    }

    fn marked_text_range(&self, _: &mut Window, _: &mut Context<Self>) -> Option<Range<usize>> {
        self.marked_range
            .as_ref()
            .map(|range| self.range_to_utf16(range))
    }

    fn unmark_text(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.marked_range = None;
        window.notify_text_input_changed(&self.focus_handle);
        cx.notify();
    }

    fn replace_text_in_range(
        &mut self,
        range_utf16: Option<Range<usize>>,
        new_text: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let range = range_utf16
            .as_ref()
            .map(|range| self.range_from_utf16(range))
            .or(self.marked_range.clone())
            .unwrap_or(self.selected_range.clone());
        self.text = format!(
            "{}{new_text}{}",
            &self.text[..range.start],
            &self.text[range.end..]
        )
        .into();
        let caret = range.start + new_text.len();
        self.selected_range = caret..caret;
        self.selection_reversed = false;
        self.marked_range = None;
        window.notify_text_input_changed(&self.focus_handle);
        cx.emit(InputEvent::Change);
        cx.notify();
    }

    fn replace_and_mark_text_in_range(
        &mut self,
        range_utf16: Option<Range<usize>>,
        new_text: &str,
        new_selected_range_utf16: Option<Range<usize>>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let range = range_utf16
            .as_ref()
            .map(|range| self.range_from_utf16(range))
            .or(self.marked_range.clone())
            .unwrap_or(self.selected_range.clone());
        self.text = format!(
            "{}{new_text}{}",
            &self.text[..range.start],
            &self.text[range.end..]
        )
        .into();
        self.marked_range =
            (!new_text.is_empty()).then(|| range.start..range.start + new_text.len());
        let insertion_start_utf16 = self.offset_to_utf16(range.start);
        let inserted_length_utf16 = new_text.encode_utf16().count();
        self.selected_range = new_selected_range_utf16
            .map(|selected| {
                self.range_from_utf16(
                    &(insertion_start_utf16 + selected.start.min(inserted_length_utf16)
                        ..insertion_start_utf16 + selected.end.min(inserted_length_utf16)),
                )
            })
            .unwrap_or_else(|| range.start + new_text.len()..range.start + new_text.len());
        self.selection_reversed = false;
        window.notify_text_input_changed(&self.focus_handle);
        cx.emit(InputEvent::Change);
        cx.notify();
    }

    fn bounds_for_range(
        &mut self,
        range_utf16: Range<usize>,
        bounds: Bounds<Pixels>,
        _: &mut Window,
        _: &mut Context<Self>,
    ) -> Option<Bounds<Pixels>> {
        let line = self.last_layout.as_ref()?;
        if line.text != self.text {
            return None;
        }
        let range = self.range_from_utf16(&range_utf16);
        let left = bounds.left() - self.scroll_offset;
        Some(Bounds::from_corners(
            point(left + line.x_for_index(range.start), bounds.top()),
            point(left + line.x_for_index(range.end), bounds.bottom()),
        ))
    }

    fn selection_bounds_for_range(
        &mut self,
        range_utf16: Range<usize>,
        bounds: Bounds<Pixels>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Vec<Bounds<Pixels>> {
        self.bounds_for_range(range_utf16, bounds, window, cx)
            .into_iter()
            .collect()
    }

    fn character_index_for_point(
        &mut self,
        point: Point<Pixels>,
        _: &mut Window,
        _: &mut Context<Self>,
    ) -> Option<usize> {
        let local = self.last_bounds?.localize(&point)?;
        let line = self.last_layout.as_ref()?;
        if line.text != self.text {
            return None;
        }
        Some(self.offset_to_utf16(line.closest_index_for_x(local.x + self.scroll_offset)))
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
enum InputSize {
    XSmall,
    #[default]
    Small,
}

/// Draws an [`InputState`] as a bordered field.
#[derive(IntoElement)]
pub struct Input {
    state: Entity<InputState>,
    size: InputSize,
}

impl Input {
    pub fn new(state: &Entity<InputState>) -> Self {
        Self {
            state: state.clone(),
            size: InputSize::default(),
        }
    }

    pub fn xsmall(mut self) -> Self {
        self.size = InputSize::XSmall;
        self
    }

    pub fn small(mut self) -> Self {
        self.size = InputSize::Small;
        self
    }
}

impl RenderOnce for Input {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let state = &self.state;
        let focus_handle = state.read(cx).focus_handle.clone();
        let focused = focus_handle.is_focused(window);
        let theme = cx.theme();
        h_flex()
            .key_context(INPUT_CONTEXT)
            .track_focus(&focus_handle)
            .cursor(CursorStyle::IBeam)
            .on_action(window.listener_for(state, InputState::backspace))
            .on_action(window.listener_for(state, InputState::delete))
            .on_action(window.listener_for(state, InputState::delete_word_left))
            .on_action(window.listener_for(state, InputState::delete_to_start))
            .on_action(window.listener_for(state, InputState::move_left))
            .on_action(window.listener_for(state, InputState::move_right))
            .on_action(window.listener_for(state, InputState::move_word_left))
            .on_action(window.listener_for(state, InputState::move_word_right))
            .on_action(window.listener_for(state, InputState::move_to_start))
            .on_action(window.listener_for(state, InputState::move_to_end))
            .on_action(window.listener_for(state, InputState::select_left))
            .on_action(window.listener_for(state, InputState::select_right))
            .on_action(window.listener_for(state, InputState::select_word_left))
            .on_action(window.listener_for(state, InputState::select_word_right))
            .on_action(window.listener_for(state, InputState::select_to_start))
            .on_action(window.listener_for(state, InputState::select_to_end))
            .on_action(window.listener_for(state, InputState::select_all))
            .on_action(window.listener_for(state, InputState::copy_selection))
            .on_action(window.listener_for(state, InputState::cut_selection))
            .on_action(window.listener_for(state, InputState::paste_clipboard))
            .on_action(window.listener_for(state, InputState::confirm))
            .on_action(window.listener_for(state, InputState::confirm_secondary))
            .on_action(window.listener_for(state, InputState::focus_next_field))
            .on_action(window.listener_for(state, InputState::focus_previous_field))
            .on_action(window.listener_for(state, InputState::show_character_palette))
            .on_mouse_down(
                MouseButton::Left,
                window.listener_for(state, InputState::on_mouse_down),
            )
            .on_mouse_up(
                MouseButton::Left,
                window.listener_for(state, InputState::on_mouse_up),
            )
            .on_mouse_up_out(
                MouseButton::Left,
                window.listener_for(state, InputState::on_mouse_up),
            )
            .on_mouse_move(window.listener_for(state, InputState::on_mouse_move))
            .w_full()
            .map(|field| match self.size {
                InputSize::XSmall => field.h_5().px_1p5().text_xs().line_height(rems(1.0)),
                InputSize::Small => field.h_6().px_2().text_sm().line_height(rems(1.125)),
            })
            .rounded(theme.radius)
            .border_1()
            .border_color(if focused {
                theme.ring
            } else {
                theme.input_border
            })
            .bg(theme.secondary)
            .child(TextElement {
                state: state.clone(),
            })
    }
}

struct TextElement {
    state: Entity<InputState>,
}

struct TextPrepaint {
    line: ShapedLine,
    scroll_offset: Pixels,
    caret: Option<PaintQuad>,
    selection: Option<PaintQuad>,
}

impl Element for TextElement {
    type RequestLayoutState = ();
    type PrepaintState = TextPrepaint;

    fn id(&self) -> Option<ElementId> {
        None
    }

    fn source_location(&self) -> Option<&'static core::panic::Location<'static>> {
        None
    }

    fn request_layout(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&gpui::InspectorElementId>,
        window: &mut Window,
        cx: &mut App,
    ) -> (LayoutId, ()) {
        let mut style = Style::default();
        style.size.width = relative(1.0).into();
        style.size.height = window.line_height().into();
        (window.request_layout(style, [], cx), ())
    }

    fn prepaint(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&gpui::InspectorElementId>,
        bounds: Bounds<Pixels>,
        _: &mut (),
        window: &mut Window,
        cx: &mut App,
    ) -> TextPrepaint {
        let state = self.state.read(cx);
        let theme = cx.theme();
        let style = window.text_style();
        let run = TextRun {
            len: state.text.len(),
            font: style.font(),
            color: style.color,
            background_color: None,
            underline: None,
            strikethrough: None,
        };
        let runs = match &state.marked_range {
            Some(marked) => vec![
                TextRun {
                    len: marked.start,
                    ..run.clone()
                },
                TextRun {
                    len: marked.end - marked.start,
                    underline: Some(UnderlineStyle {
                        color: Some(run.color),
                        thickness: px(1.0),
                        wavy: false,
                    }),
                    ..run.clone()
                },
                TextRun {
                    len: state.text.len() - marked.end,
                    ..run
                },
            ]
            .into_iter()
            .filter(|run| run.len > 0)
            .collect(),
            None => vec![run],
        };
        let font_size = style.font_size.to_pixels(window.rem_size());
        let line = window
            .text_system()
            .shape_line(state.text.clone(), font_size, &runs, None);

        // Scroll just enough to keep the caret inside the field.
        let caret_width = px(1.5);
        let caret_x = line.x_for_index(state.cursor_offset());
        let visible_width = bounds.size.width - caret_width;
        let mut scroll_offset = state.scroll_offset;
        if caret_x - scroll_offset > visible_width {
            scroll_offset = caret_x - visible_width;
        } else if caret_x < scroll_offset {
            scroll_offset = caret_x;
        }
        scroll_offset = scroll_offset.min((line.width() - visible_width).max(px(0.0)));
        let left = bounds.left() - scroll_offset;

        let focused = state.focus_handle.is_focused(window);
        let (selection, caret) = if !focused {
            (None, None)
        } else if state.selected_range.is_empty() {
            let caret = fill(
                Bounds::new(
                    point(left + caret_x, bounds.top()),
                    size(caret_width, bounds.size.height),
                ),
                theme.caret,
            );
            (None, Some(caret))
        } else {
            let selection = fill(
                Bounds::from_corners(
                    point(
                        left + line.x_for_index(state.selected_range.start),
                        bounds.top(),
                    ),
                    point(
                        left + line.x_for_index(state.selected_range.end),
                        bounds.bottom(),
                    ),
                ),
                theme.selection,
            );
            (Some(selection), None)
        };
        TextPrepaint {
            line,
            scroll_offset,
            caret,
            selection,
        }
    }

    fn paint(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&gpui::InspectorElementId>,
        bounds: Bounds<Pixels>,
        _: &mut (),
        prepaint: &mut TextPrepaint,
        window: &mut Window,
        cx: &mut App,
    ) {
        let focus_handle = self.state.read(cx).focus_handle.clone();
        window.handle_input(
            &focus_handle,
            ElementInputHandler::new(bounds, self.state.clone()),
            cx,
        );
        let origin = point(bounds.left() - prepaint.scroll_offset, bounds.top());
        let line_height = window.line_height();
        window.with_content_mask(Some(ContentMask { bounds }), |window| {
            if let Some(selection) = prepaint.selection.take() {
                window.paint_quad(selection);
            }
            prepaint
                .line
                .paint(origin, line_height, gpui::TextAlign::Left, None, window, cx)
                .ok();
            if let Some(caret) = prepaint.caret.take() {
                window.paint_quad(caret);
            }
        });
        let line = prepaint.line.clone();
        let scroll_offset = prepaint.scroll_offset;
        self.state.update(cx, |state, _| {
            state.last_layout = Some(line);
            state.last_bounds = Some(bounds);
            state.scroll_offset = scroll_offset;
        });
    }
}

#[cfg(test)]
mod tests {
    use super::{word_end_after, word_start_before};

    #[test]
    fn word_motion_skips_separators_then_one_word() {
        let text = "12.5 kg";
        assert_eq!(word_start_before(text, text.len()), 5);
        assert_eq!(
            word_start_before(text, 5),
            3,
            "from before the space to the start of 5"
        );
        assert_eq!(word_start_before(text, 0), 0);
        assert_eq!(word_end_after(text, 0), 2);
        assert_eq!(word_end_after(text, 2), 4, "skips the point, then reads 5");
        assert_eq!(word_end_after(text, text.len()), text.len());
    }
}
