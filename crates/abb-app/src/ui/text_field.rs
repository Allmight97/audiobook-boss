use std::cell::Cell;
use std::rc::Rc;

use gpui::{
    div, prelude::*, px, AnyElement, App, Entity, Focusable, IntoElement, Role, SharedString,
    Subscription, Window,
};
use gpui_base::input::{
    Input, InputAccessibility, InputBaseState, InputEvent, InputMode, InputModeKind, InputState,
    Textarea, TextareaMode, TextareaState,
};
use gpui_base::A11yDisabledExt as _;

use crate::theme::{color, Theme};

pub type ChangeHandler = Rc<dyn Fn(SharedString, &mut Window, &mut App)>;

pub struct Field<M: InputModeKind> {
    state: Entity<InputBaseState<M>>,
    keeps_caret: Rc<Cell<bool>>,
    _subscription: Subscription,
}

pub type TextField = Field<InputMode>;
pub type TextArea = Field<TextareaMode>;

fn semantics(role: Role, name: SharedString, placeholder: SharedString) -> InputAccessibility {
    InputAccessibility::new(Some(role))
        .with_label(Some(name))
        .with_placeholder(Some(placeholder))
}

impl<M: InputModeKind> Field<M> {
    fn watch(
        state: Entity<InputBaseState<M>>,
        accessibility: InputAccessibility,
        on_change: ChangeHandler,
        window: &mut Window,
        cx: &mut App,
    ) -> Self {
        state.update(cx, |state, _| state.set_accessibility(accessibility));
        let keeps_caret = Rc::new(Cell::new(false));
        let caret = Rc::clone(&keeps_caret);
        let subscription =
            window.subscribe(&state, cx, move |state, event, window, cx| match event {
                InputEvent::Change => {
                    let value = state.read(cx).value();
                    on_change(value, window, cx);
                }
                InputEvent::Focus if window.is_a11y_active() && !caret.get() => {
                    state.update(cx, |state, cx| state.select_all(window, cx));
                }
                InputEvent::Blur => caret.set(!window.is_window_active()),
                InputEvent::PressEnter { .. } | InputEvent::Focus => {}
            });
        Self {
            state,
            keeps_caret,
            _subscription: subscription,
        }
    }

    pub fn state(&self) -> &Entity<InputBaseState<M>> {
        &self.state
    }

    pub fn value(&self, cx: &App) -> SharedString {
        self.state.read(cx).value()
    }

    pub fn is_focused(&self, window: &Window, cx: &App) -> bool {
        self.state.read(cx).focus_handle(cx).is_focused(window)
    }

    pub fn set(&self, value: &str, window: &mut Window, cx: &mut App) {
        let value = SharedString::from(value.to_string());
        self.state
            .update(cx, |state, cx| state.set_value(value, window, cx));
    }

    pub fn sync(&self, external: &str, window: &mut Window, cx: &mut App) -> bool {
        if self.is_focused(window, cx) || self.value(cx).as_ref() == external {
            return false;
        }
        self.set(external, window, cx);
        true
    }
}

impl TextField {
    pub fn new(
        name: impl Into<SharedString>,
        placeholder: impl Into<SharedString>,
        on_change: impl Fn(SharedString, &mut Window, &mut App) + 'static,
        window: &mut Window,
        cx: &mut App,
    ) -> Self {
        let placeholder = placeholder.into();
        let accessibility = semantics(Role::TextInput, name.into(), placeholder.clone());
        let state = cx.new(|cx| InputState::new(window, cx).placeholder(placeholder));
        Self::watch(state, accessibility, Rc::new(on_change), window, cx)
    }

    pub fn password(
        name: impl Into<SharedString>,
        placeholder: impl Into<SharedString>,
        on_change: impl Fn(SharedString, &mut Window, &mut App) + 'static,
        window: &mut Window,
        cx: &mut App,
    ) -> Self {
        let placeholder = placeholder.into();
        let accessibility = semantics(Role::PasswordInput, name.into(), placeholder.clone())
            .with_value_exposed(false);
        let state = cx.new(|cx| {
            InputState::new(window, cx)
                .placeholder(placeholder)
                .masked(true)
        });
        Self::watch(state, accessibility, Rc::new(on_change), window, cx)
    }

    pub fn render(&self, theme: &Theme) -> AnyElement {
        frame(theme, &self.keeps_caret)
            .child(Input::new(&self.state))
            .a11y_disabled(false)
            .into_any_element()
    }
}

impl TextArea {
    pub fn new(
        name: impl Into<SharedString>,
        placeholder: impl Into<SharedString>,
        rows: usize,
        on_change: impl Fn(SharedString, &mut Window, &mut App) + 'static,
        window: &mut Window,
        cx: &mut App,
    ) -> Self {
        let placeholder = placeholder.into();
        let accessibility = semantics(Role::MultilineTextInput, name.into(), placeholder.clone());
        let state = cx.new(|cx| {
            let mut state = TextareaState::new(window, cx).placeholder(placeholder);
            state.set_auto_grow(rows, rows.max(1) * 4, cx);
            state
        });
        Self::watch(state, accessibility, Rc::new(on_change), window, cx)
    }

    pub fn render(&self, theme: &Theme) -> AnyElement {
        frame(theme, &self.keeps_caret)
            .child(Textarea::new(&self.state))
            .a11y_disabled(false)
            .into_any_element()
    }
}

fn frame(theme: &Theme, keeps_caret: &Rc<Cell<bool>>) -> gpui::Div {
    let clicked = Rc::clone(keeps_caret);
    div()
        .capture_any_mouse_down(move |_, _, _| clicked.set(true))
        .w_full()
        .min_w(px(0.0))
        .px(px(10.0))
        .py(px(5.0))
        .rounded(px(7.0))
        .border_1()
        .border_color(color(theme.border_primary))
        .bg(color(theme.bg_input))
        .text_size(px(crate::ui::BODY_TEXT))
        .text_color(color(theme.text_primary))
        .shadow_sm()
}

#[cfg(test)]
#[path = "text_field_tests.rs"]
mod tests;
