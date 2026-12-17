//! Buttons. Can also open a [`PopupMenu`].

use gpui::prelude::*;
use gpui::{
    Action, AnyElement, AnyView, App, Bounds, ClickEvent, Div, ElementId, Hsla, Pixels, Role,
    SharedString, StyleRefinement, Toggled, Window, anchored, canvas, deferred, div, px, svg,
};
use std::cell::Cell;
use std::rc::Rc;
use std::sync::Arc;

use super::popup_menu::CloseHandler;
use super::tooltip::{TOOLTIP_DELAY, Tooltip};
use crate::theme::ActiveTheme;

use super::{CARET_DOWN_ICON, IconPath, PopupMenu};

type ClickHandler = Rc<dyn Fn(&ClickEvent, &mut Window, &mut App)>;
type MenuBuilder = Rc<dyn Fn(PopupMenu, &mut Window, &mut App) -> PopupMenu>;
type TooltipBuilder = Rc<dyn Fn(&mut Window, &mut App) -> AnyView>;

#[derive(Default)]
struct MenuState {
    open: bool,
    trigger: Rc<Cell<Bounds<Pixels>>>, // where the menu is drawn, so we can register the clicks inside it correctly.
}

impl MenuState {
    fn set_open(state: &gpui::Entity<Self>, open: bool, cx: &mut App) {
        state.update(cx, |state, cx| {
            state.open = open;
            cx.notify();
        });
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ButtonStyle {
    #[default]
    Filled,
    /// A box one shade lighter than the toolbar
    Subtle,
    Primary,
    Ghost,
    Outline,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ButtonSize {
    XSmall,
    #[default]
    Small,
}

#[derive(IntoElement)]
pub struct Button {
    id: ElementId,
    base: Div,
    style: ButtonStyle,
    size: ButtonSize,
    icon: Option<SharedString>,
    label: Option<SharedString>,
    children: Vec<AnyElement>,
    selected: bool,
    disabled: bool,
    dropdown_caret: bool,
    tooltip: Option<TooltipBuilder>,
    click_handler: Option<ClickHandler>,
    menu: Option<MenuBuilder>,
}

impl Button {
    pub fn new(id: impl Into<ElementId>) -> Self {
        Self {
            id: id.into(),
            base: div(),
            style: ButtonStyle::default(),
            size: ButtonSize::default(),
            icon: None,
            label: None,
            children: Vec::new(),
            selected: false,
            disabled: false,
            dropdown_caret: false,
            tooltip: None,
            click_handler: None,
            menu: None,
        }
    }

    pub fn ghost(mut self) -> Self {
        self.style = ButtonStyle::Ghost;
        self
    }

    pub fn outline(mut self) -> Self {
        self.style = ButtonStyle::Outline;
        self
    }

    pub fn primary(mut self) -> Self {
        self.style = ButtonStyle::Primary;
        self
    }

    pub fn subtle(mut self) -> Self {
        self.style = ButtonStyle::Subtle;
        self
    }

    pub fn xsmall(mut self) -> Self {
        self.size = ButtonSize::XSmall;
        self
    }

    pub fn small(mut self) -> Self {
        self.size = ButtonSize::Small;
        self
    }

    pub fn icon(mut self, icon: impl IconPath) -> Self {
        self.icon = Some(icon.path());
        self
    }

    pub fn label(mut self, label: impl Into<SharedString>) -> Self {
        self.label = Some(label.into());
        self
    }

    pub fn selected(mut self, selected: bool) -> Self {
        self.selected = selected;
        self
    }

    pub fn disabled(mut self, disabled: bool) -> Self {
        self.disabled = disabled;
        self
    }

    // For buttons that open a menu
    pub fn dropdown_caret(mut self, show: bool) -> Self {
        self.dropdown_caret = show;
        self
    }

    pub fn tooltip(mut self, text: impl Into<SharedString>) -> Self {
        self.tooltip = Some(Rc::new(Tooltip::text(text)));
        self
    }

    pub fn tooltip_with_action(
        mut self,
        text: impl Into<SharedString>,
        action: &dyn Action,
        context: Option<&str>,
    ) -> Self {
        self.tooltip = Some(Rc::new(Tooltip::with_action(text, action, context)));
        self
    }

    pub fn on_click(
        mut self,
        handler: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
    ) -> Self {
        self.click_handler = Some(Rc::new(handler));
        self
    }

    /// Opens the menu that `build` returns when the button is clicked
    pub fn dropdown_menu(
        mut self,
        build: impl Fn(PopupMenu, &mut Window, &mut App) -> PopupMenu + 'static,
    ) -> Self {
        self.menu = Some(Rc::new(build));
        self
    }
}

impl Styled for Button {
    fn style(&mut self) -> &mut StyleRefinement {
        self.base.style()
    }
}

impl ParentElement for Button {
    fn extend(&mut self, elements: impl IntoIterator<Item = AnyElement>) {
        self.children.extend(elements);
    }
}

struct Palette {
    background: Hsla,
    hover: Hsla,
    active: Hsla,
    foreground: Hsla,
    border: Hsla,
}

fn palette(style: ButtonStyle, selected: bool, cx: &App) -> Palette {
    let theme = cx.theme();
    let transparent = gpui::transparent_black();
    if selected || style == ButtonStyle::Primary {
        return Palette {
            background: theme.primary,
            hover: theme.primary,
            active: theme.primary,
            foreground: theme.primary_foreground,
            border: theme.border,
        };
    }
    match style {
        ButtonStyle::Filled => Palette {
            background: theme.button,
            hover: theme.button_hover,
            active: theme.button_active,
            foreground: theme.button_foreground,
            border: theme.border,
        },
        ButtonStyle::Subtle => Palette {
            background: theme.background,
            hover: theme.button_hover,
            active: theme.button_active,
            foreground: theme.foreground,
            border: transparent,
        },
        ButtonStyle::Ghost | ButtonStyle::Outline | ButtonStyle::Primary => Palette {
            background: transparent,
            hover: theme.secondary_hover,
            active: theme.secondary_active,
            foreground: theme.foreground,
            border: if style == ButtonStyle::Outline {
                theme.border
            } else {
                transparent
            },
        },
    }
}

impl RenderOnce for Button {
    fn render(mut self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let mut palette = palette(self.style, self.selected, cx);
        if let Some(color) = self.text_style().color {
            palette.foreground = color;
        }
        let radius = cx.theme().radius;
        let icon_only = self.label.is_none() && self.children.is_empty() && !self.dropdown_caret;
        let interactive = !self.disabled;

        // stateless button keeps its menus open state in the element tree
        let menu_state = self.menu.as_ref().map(|_| {
            let key = ElementId::NamedChild(Arc::new(self.id.clone()), "menu".into());
            window.use_keyed_state(key, cx, |_, _| MenuState::default())
        });
        let menu_open = menu_state.as_ref().is_some_and(|state| state.read(cx).open);

        let button = self
            .base
            .id(self.id.clone())
            .role(Role::Button)
            .when(self.selected, |button| button.aria_toggled(Toggled::True))
            .relative()
            .flex()
            .flex_shrink_0()
            .items_center()
            .justify_center()
            .gap_1()
            .rounded(radius)
            .whitespace_nowrap()
            .text_color(palette.foreground)
            .bg(if menu_open {
                palette.active
            } else {
                palette.background
            })
            .map(|button| match (self.size, icon_only) {
                (ButtonSize::XSmall, true) => button.size_5(),
                (ButtonSize::Small, true) => button.size_6(),
                (ButtonSize::XSmall, false) => button.h_5().px_1().text_xs(),
                (ButtonSize::Small, false) => button.h_6().px_2().text_sm(),
            })
            .when(self.disabled, |button| button.opacity(0.5))
            .when(self.style == ButtonStyle::Outline, |button| {
                button.border_1().border_color(palette.border)
            })
            .when(interactive, |button| {
                button
                    .hover(move |style| style.bg(palette.hover))
                    .active(move |style| style.bg(palette.active))
            })
            .when_some(self.icon, |button, path| {
                let size = match self.size {
                    ButtonSize::XSmall => px(14.0),
                    ButtonSize::Small => px(16.0),
                };
                button.child(
                    svg()
                        .path(path)
                        .size(size)
                        .flex_none()
                        .text_color(palette.foreground),
                )
            })
            .when_some(self.label, |button, label| {
                button.child(div().min_w_0().text_ellipsis().child(label))
            })
            .children(self.children)
            .when(self.dropdown_caret, |button| {
                button.justify_between().child(
                    svg()
                        .path(CARET_DOWN_ICON)
                        .size(px(14.0))
                        .flex_none()
                        .text_color(palette.foreground),
                )
            })
            .when_some(self.tooltip.filter(|_| !menu_open), |button, tooltip| {
                button
                    .tooltip(move |window, cx| tooltip(window, cx))
                    .tooltip_show_delay(TOOLTIP_DELAY)
            });

        let Some((build_menu, state)) = self.menu.zip(menu_state) else {
            return button
                .when_some(
                    self.click_handler.filter(|_| interactive),
                    |button, handler| {
                        button.on_click(move |event, window, cx| handler(event, window, cx))
                    },
                )
                .into_any_element();
        };

        let trigger = state.read(cx).trigger.clone();
        let toggle_state = state.clone();
        let button = button
            .child(
                canvas(move |bounds, _, _| trigger.set(bounds), |_, _, _, _| {})
                    .absolute()
                    .size_full(),
            )
            .when(interactive, |button| {
                button.on_click(move |_, _, cx| {
                    let open = toggle_state.read(cx).open;
                    MenuState::set_open(&toggle_state, !open, cx);
                })
            });
        let menu = menu_open.then(|| {
            let close_state = state.clone();
            let close: CloseHandler =
                Rc::new(move |_, cx| MenuState::set_open(&close_state, false, cx));
            let dismiss_state = state.clone();
            let list = build_menu(PopupMenu::default(), window, cx)
                .render(close, window, cx)
                .occlude()
                .on_mouse_down_out(move |event, _, cx| {
                    // a press on the button itself closes the menu through its click handler
                    if !dismiss_state
                        .read(cx)
                        .trigger
                        .get()
                        .contains(&event.position)
                    {
                        MenuState::set_open(&dismiss_state, false, cx);
                    }
                });
            // The absolutely positioned wrapper puts the menu's origin at the button's bottom left corner.
            // `deferred` draws it above everything else
            div().absolute().top_full().left_0().mt_1().child(
                deferred(anchored().snap_to_window_with_margin(px(8.0)).child(list))
                    .with_priority(2),
            )
        });
        div()
            .relative()
            .flex_shrink_0()
            .child(button)
            .children(menu)
            .into_any_element()
    }
}
