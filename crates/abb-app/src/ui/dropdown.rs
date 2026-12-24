use std::rc::Rc;

use gpui::{div, prelude::*, px, App, Context, IntoElement, RenderOnce, SharedString, Window};

use crate::theme::{color, Theme};
use crate::ui::menu::{Menu, MenuItem, Pick, Toggle};

pub type MenuToggle = Box<dyn Fn(bool, &mut Window, &mut App)>;

pub fn menu_toggle<V: 'static>(
    id: impl Into<SharedString>,
    open_menu: fn(&mut V) -> &mut Option<SharedString>,
    cx: &Context<V>,
) -> MenuToggle {
    let id = id.into();
    let listener = cx.listener(move |view: &mut V, open: &bool, _, cx| {
        let menu = open_menu(view);
        if *open {
            *menu = Some(id.clone());
        } else if menu.as_ref() == Some(&id) {
            *menu = None;
        }
        cx.notify();
    });
    Box::new(move |open, window, cx| listener(&open, window, cx))
}

#[derive(IntoElement)]
pub struct Dropdown {
    id: SharedString,
    label: SharedString,
    options: Vec<SharedString>,
    selected: Option<usize>,
    unselected: Option<SharedString>,
    open: bool,
    disabled: bool,
    theme: Theme,
    on_toggle: Toggle,
    on_choose: Pick,
}

impl Dropdown {
    pub fn new(
        id: impl Into<SharedString>,
        label: impl Into<SharedString>,
        options: Vec<SharedString>,
        theme: &Theme,
    ) -> Self {
        Self {
            id: id.into(),
            label: label.into(),
            options,
            selected: None,
            unselected: None,
            open: false,
            disabled: false,
            theme: *theme,
            on_toggle: Rc::new(|_, _, _| {}),
            on_choose: Rc::new(|_, _, _| {}),
        }
    }

    pub fn selected(mut self, selected: Option<usize>) -> Self {
        self.selected = selected;
        self
    }

    pub fn unselected(mut self, text: impl Into<SharedString>) -> Self {
        self.unselected = Some(text.into());
        self
    }

    pub fn open(mut self, open: bool) -> Self {
        self.open = open;
        self
    }

    pub fn disabled(mut self, disabled: bool) -> Self {
        self.disabled = disabled;
        self
    }

    pub fn on_toggle(mut self, handler: impl Fn(bool, &mut Window, &mut App) + 'static) -> Self {
        self.on_toggle = Rc::new(handler);
        self
    }

    pub fn on_choose(mut self, handler: impl Fn(usize, &mut Window, &mut App) + 'static) -> Self {
        self.on_choose = Rc::new(handler);
        self
    }
}

impl RenderOnce for Dropdown {
    fn render(self, _: &mut Window, _: &mut App) -> impl IntoElement {
        let current = self
            .selected
            .and_then(|index| self.options.get(index).cloned())
            .or(self.unselected)
            .unwrap_or_else(|| self.label.clone());
        let theme = &self.theme;
        let id = self.id.clone();
        let trigger = div()
            .id(SharedString::from(format!("{}-trigger", self.id)))
            .debug_selector(move || format!("dropdown-{id}"))
            .flex()
            .flex_row()
            .items_center()
            .justify_between()
            .gap(px(8.0))
            .h(px(28.0))
            .px(px(10.0))
            .rounded(px(7.0))
            .border_1()
            .border_color(color(theme.border_primary))
            .bg(color(theme.bg_input))
            .text_size(px(crate::ui::BODY_TEXT))
            .whitespace_nowrap()
            .child(current.clone())
            .child(
                div()
                    .text_xs()
                    .text_color(color(theme.text_muted))
                    .child("▾"),
            );
        let items = self
            .options
            .into_iter()
            .enumerate()
            .map(|(index, label)| MenuItem {
                label,
                selector: SharedString::from(format!("dropdown-{}-option-{index}", self.id)),
                chosen: Some(index) == self.selected,
            })
            .collect();
        Menu {
            id: SharedString::from(format!("{}-menu", self.id)),
            label: self.label,
            value: Some(current),
            trigger,
            items,
            open: self.open,
            disabled: self.disabled,
            theme: self.theme,
            on_toggle: self.on_toggle,
            on_pick: self.on_choose,
            anchor: None,
            style: Default::default(),
        }
    }
}

#[cfg(test)]
#[path = "dropdown_tests.rs"]
mod tests;
