use gpui::{
    actions, deferred, div, prelude::*, px, AnyElement, App, FocusHandle, IntoElement, KeyBinding,
    SharedString, Window,
};
use gpui_base::FocusTrapElement;

use crate::theme::{alpha_color, color, Theme};
use crate::ui::section_header;

actions!(abb_dialog, [DismissDialog]);

pub const DIALOG_CONTEXT: &str = "AbbDialog";

pub fn bind_keys(cx: &mut App) {
    cx.bind_keys([KeyBinding::new(
        "escape",
        DismissDialog,
        Some(DIALOG_CONTEXT),
    )]);
}

pub struct DialogSlots {
    pub title: SharedString,
    pub body: AnyElement,
    pub footer: AnyElement,
}

pub fn dialog(
    id: &'static str,
    focus: &FocusHandle,
    slots: DialogSlots,
    theme: &Theme,
    on_dismiss: impl Fn(&mut Window, &mut App) + 'static,
) -> impl IntoElement {
    let card = div()
        .id((id, 0usize))
        .key_context(DIALOG_CONTEXT)
        .track_focus(focus)
        .on_action(move |_: &DismissDialog, window, cx| on_dismiss(window, cx))
        .flex()
        .flex_col()
        .gap(px(12.0))
        .w(px(560.0))
        .max_w_full()
        .max_h(gpui::relative(0.85))
        .p(px(20.0))
        .rounded(px(10.0))
        .border_1()
        .border_color(color(theme.border_primary))
        .bg(color(theme.bg_panel))
        .text_color(color(theme.text_primary))
        .shadow_lg()
        .child(section_header(slots.title))
        .child(
            div()
                .id((id, 1usize))
                .flex()
                .flex_col()
                .gap(px(8.0))
                .overflow_y_scroll()
                .child(slots.body),
        )
        .child(
            div()
                .flex()
                .flex_row()
                .flex_wrap()
                .justify_end()
                .gap(px(8.0))
                .child(slots.footer),
        )
        .focus_trap((id, 2usize), focus);
    deferred(
        div()
            .id((id, 3usize))
            .debug_selector(move || id.to_string())
            .absolute()
            .inset_0()
            .size_full()
            .flex()
            .items_center()
            .justify_center()
            .p(px(16.0))
            .bg(alpha_color(theme.modal_backdrop))
            .occlude()
            .child(card),
    )
    .with_priority(2)
}
