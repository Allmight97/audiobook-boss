use std::rc::Rc;

use gpui::{
    anchored, deferred, div, prelude::*, px, App, Context, IntoElement, RenderOnce, SharedString,
    Window,
};
use gpui_base::Select;

use crate::theme::{color, Theme};

type Toggle = Rc<dyn Fn(bool, &mut Window, &mut App)>;
type Choose = Rc<dyn Fn(usize, &mut Window, &mut App)>;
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
    open: bool,
    disabled: bool,
    theme: Theme,
    on_toggle: Toggle,
    on_choose: Choose,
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

    fn current(&self) -> SharedString {
        self.selected
            .and_then(|index| self.options.get(index).cloned())
            .unwrap_or_else(|| self.label.clone())
    }

    fn trigger(&self) -> impl IntoElement {
        let theme = &self.theme;
        let open = self.open;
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
            .child(self.current())
            .child(
                div()
                    .text_xs()
                    .text_color(color(theme.text_muted))
                    .child("▾"),
            );
        if self.disabled {
            return trigger.opacity(0.5).cursor_default();
        }
        let toggle = Rc::clone(&self.on_toggle);
        trigger
            .cursor_pointer()
            .on_click(move |_, window, cx| toggle(!open, window, cx))
    }

    fn menu(&self) -> impl IntoElement {
        let theme = &self.theme;
        let close = Rc::clone(&self.on_toggle);
        let rows = self.options.iter().enumerate().map(|(index, option)| {
            let choose = Rc::clone(&self.on_choose);
            let close = Rc::clone(&self.on_toggle);
            let id = self.id.clone();
            let row = div()
                .id(SharedString::from(format!("{}-option-{index}", self.id)))
                .debug_selector(move || format!("dropdown-{id}-option-{index}"))
                .px(px(12.0))
                .py(px(5.0))
                .text_size(px(crate::ui::BODY_TEXT))
                .whitespace_nowrap()
                .cursor_pointer()
                .hover(|style| style.bg(color(theme.bg_hover)))
                .on_click(move |_, window, cx| {
                    close(false, window, cx);
                    choose(index, window, cx);
                })
                .child(option.clone());
            if Some(index) == self.selected {
                row.font_weight(gpui::FontWeight::SEMIBOLD)
            } else {
                row
            }
        });
        deferred(
            anchored().child(
                div()
                    .id(SharedString::from(format!("{}-menu", self.id)))
                    .occlude()
                    .mt(px(4.0))
                    .min_w(px(140.0))
                    .max_h(px(280.0))
                    .overflow_y_scroll()
                    .py(px(4.0))
                    .rounded(px(8.0))
                    .border_1()
                    .border_color(color(theme.border_secondary))
                    .bg(color(theme.bg_panel))
                    .text_color(color(theme.text_primary))
                    .shadow_md()
                    .on_mouse_down_out(move |_, window, cx| close(false, window, cx))
                    .children(rows),
            ),
        )
        .with_priority(1)
    }
}

impl RenderOnce for Dropdown {
    fn render(self, _: &mut Window, _: &mut App) -> impl IntoElement {
        let toggle = Rc::clone(&self.on_toggle);
        let menu = (self.open && !self.disabled).then(|| self.menu());
        Select::new(SharedString::from(format!("{}-select", self.id)))
            .open(self.open)
            .disabled(self.disabled)
            .accessibility_label(self.label.clone())
            .accessibility_value(self.current())
            .on_open_change(move |open, window, cx| toggle(open, window, cx))
            .flex_none()
            .child(self.trigger())
            .children(menu)
    }
}

#[cfg(test)]
#[path = "dropdown_tests.rs"]
mod tests;
