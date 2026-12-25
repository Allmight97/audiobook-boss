use abb_engine::app_settings::SettingsIntent;
use gpui::{
    accesskit::Toggled, div, prelude::*, px, AnyElement, App, Context, ElementId, Role,
    SharedString, Window,
};
use gpui_base::{Checkbox, CheckboxState};

use super::AppSettingsModal;
use crate::theme::{color, Theme};
use crate::ui::press::pressable;
use crate::ui::{focus_ring, focusable, inert, section_header, Ring};

pub(super) fn rule(theme: &Theme) -> gpui::Div {
    div().w_full().h(px(1.0)).bg(color(theme.border_primary))
}

pub(super) fn section(title: &'static str) -> gpui::Div {
    div()
        .flex()
        .flex_col()
        .gap(px(6.0))
        .child(section_header(title))
}

pub(super) fn checkbox_option(
    id: impl Into<ElementId>,
    selector: impl Into<SharedString>,
    label: impl Into<SharedString>,
    checked: bool,
    theme: &Theme,
    on_change: impl Fn(bool, &mut Window, &mut App) + 'static,
) -> AnyElement {
    let selector = selector.into();
    let label = label.into();
    focus_ring(pressable(Checkbox::new(id)), Ring::Inside, theme)
        .checked(checked)
        .accessibility_label(label.clone())
        .accessibility_id(selector.clone())
        .debug_selector(move || selector.to_string())
        .on_change(move |state, _, window, cx| {
            on_change(state == CheckboxState::Checked, window, cx)
        })
        .flex()
        .flex_row()
        .items_center()
        .gap(px(6.0))
        .cursor_pointer()
        .child(
            div()
                .size(px(14.0))
                .flex()
                .items_center()
                .justify_center()
                .rounded(px(3.0))
                .border_1()
                .border_color(color(theme.border_secondary))
                .text_xs()
                .child(if checked { "✓" } else { "" }),
        )
        .child(div().text_sm().child(label))
        .into_any_element()
}

pub(super) fn radio_option(
    id: &'static str,
    label: impl Into<SharedString>,
    selected: bool,
    disabled: bool,
    intent: SettingsIntent,
    theme: &Theme,
    cx: &Context<AppSettingsModal>,
) -> AnyElement {
    let label = label.into();
    let ring_color = if selected {
        theme.button_fill
    } else {
        theme.border_secondary
    };
    let dot = selected.then(|| {
        div()
            .size(px(6.0))
            .rounded(px(3.0))
            .bg(color(theme.button_fill))
    });
    let row = div()
        .id(id)
        .debug_selector(move || id.into())
        .flex()
        .flex_row()
        .items_center()
        .gap(px(6.0))
        .child(
            div()
                .size(px(14.0))
                .flex()
                .items_center()
                .justify_center()
                .rounded(px(7.0))
                .border_1()
                .border_color(color(ring_color))
                .children(dot),
        )
        .child(div().text_sm().child(label.clone()))
        .aria_toggled(if selected {
            Toggled::True
        } else {
            Toggled::False
        });
    if disabled {
        inert(row.opacity(0.5).cursor_default(), Role::RadioButton, label)
    } else {
        focusable(
            row.cursor_pointer()
                .on_click(cx.listener(move |view, _, _, cx| {
                    view.dispatch_settings(intent.clone(), cx);
                })),
            Role::RadioButton,
            label,
            theme,
        )
    }
}
