//! Popup/dropdown buttons.

use gpui::prelude::*;
use gpui::{
    AnyElement, App, ClickEvent, Div, Pixels, SharedString, Stateful, Window, div, px, svg,
};
use std::rc::Rc;

use super::{ActiveTheme, CHECKMARK_ICON, h_flex, v_flex};

type ClickHandler = Rc<dyn Fn(&ClickEvent, &mut Window, &mut App)>;
type ElementBuilder = Rc<dyn Fn(&mut Window, &mut App) -> AnyElement>;

pub(super) type CloseHandler = Rc<dyn Fn(&mut Window, &mut App)>;

const MENU_MIN_WIDTH: f32 = 160.0;

enum ItemContent {
    Label(SharedString),
    Element(ElementBuilder),
}

pub struct PopupMenuItem {
    content: ItemContent,
    checked: bool,
    handler: Option<ClickHandler>,
}

impl PopupMenuItem {
    pub fn new(label: impl Into<SharedString>) -> Self {
        Self::with_content(ItemContent::Label(label.into()))
    }

    /// item that shows an arbritary element instad of a label
    pub fn element<E: IntoElement>(builder: impl Fn(&mut Window, &mut App) -> E + 'static) -> Self {
        Self::with_content(ItemContent::Element(Rc::new(move |window, cx| {
            builder(window, cx).into_any_element()
        })))
    }

    fn with_content(content: ItemContent) -> Self {
        Self {
            content,
            checked: false,
            handler: None,
        }
    }

    pub fn checked(mut self, checked: bool) -> Self {
        self.checked = checked;
        self
    }

    pub fn on_click(
        mut self,
        handler: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
    ) -> Self {
        self.handler = Some(Rc::new(handler));
        self
    }
}

enum MenuEntry {
    Item(PopupMenuItem),
    Label(SharedString),
    Separator,
}

#[derive(Default)]
pub struct PopupMenu {
    entries: Vec<MenuEntry>,
    max_height: Option<Pixels>,
}

impl PopupMenu {
    pub fn item(mut self, item: PopupMenuItem) -> Self {
        self.entries.push(MenuEntry::Item(item));
        self
    }

    /// Heading label above the items
    pub fn label(mut self, text: impl Into<SharedString>) -> Self {
        self.entries.push(MenuEntry::Label(text.into()));
        self
    }

    pub fn separator(mut self) -> Self {
        self.entries.push(MenuEntry::Separator);
        self
    }

    /// Limits the menu's height; longer menus scroll.
    pub fn max_h(mut self, height: Pixels) -> Self {
        self.max_height = Some(height);
        self
    }

    pub(super) fn render(
        self,
        close: CloseHandler,
        window: &mut Window,
        cx: &mut App,
    ) -> Stateful<Div> {
        let theme = cx.theme().clone();
        let mut list = v_flex()
            .id("popup-menu")
            .when_some(self.max_height, |list, height| {
                list.max_h(height).overflow_y_scroll()
            })
            .min_w(px(MENU_MIN_WIDTH))
            .p_1()
            .gap_0p5()
            .rounded(theme.radius)
            .border_1()
            .border_color(theme.border)
            .bg(theme.popover)
            .text_color(theme.popover_foreground)
            .text_sm()
            .shadow_md();
        for (index, entry) in self.entries.into_iter().enumerate() {
            list = match entry {
                MenuEntry::Separator => list.child(div().my_1().h(px(1.0)).bg(theme.border)),
                MenuEntry::Label(text) => list.child(
                    div()
                        .px_2()
                        .py_0p5()
                        .text_xs()
                        .text_color(theme.muted_foreground)
                        .child(text),
                ),
                MenuEntry::Item(item) => {
                    let content = match &item.content {
                        ItemContent::Label(text) => div().child(text.clone()).into_any_element(),
                        ItemContent::Element(builder) => builder(window, cx),
                    };
                    let check = svg()
                        .path(CHECKMARK_ICON)
                        .size_3()
                        .flex_none()
                        .text_color(theme.popover_foreground)
                        .when(!item.checked, |check| check.invisible());
                    let (handler, close) = (item.handler, close.clone());
                    list.child(
                        h_flex()
                            .id(("menu-item", index))
                            .gap_2()
                            .px_2()
                            .py_1()
                            .rounded(theme.radius)
                            .hover(|row| row.bg(theme.list_hover))
                            .child(check)
                            .child(content)
                            .on_click(move |event, window, cx| {
                                if let Some(handler) = &handler {
                                    handler(event, window, cx);
                                }
                                close(window, cx);
                            }),
                    )
                }
            };
        }
        list
    }
}
