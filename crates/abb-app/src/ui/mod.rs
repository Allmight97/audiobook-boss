pub mod cover_cache;
pub mod dialog;
pub mod dropdown;
pub mod text_field;

use gpui::{
    div, prelude::*, px, relative, App, ClickEvent, Div, ElementId, FontWeight, IntoElement,
    SharedString, Stateful, Window,
};
use gpui_base::{Checkbox, CheckboxState, Progress, SelectableText};

use crate::theme::{color, Theme};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Tone {
    Primary,
    Secondary,
    Danger,
    Ghost,
}

struct ToneColors {
    fill: Option<u32>,
    text: u32,
    border: Option<u32>,
}

fn tone_colors(tone: Tone, theme: &Theme) -> ToneColors {
    match tone {
        Tone::Primary => ToneColors {
            fill: Some(theme.button_fill),
            text: theme.text_inverse,
            border: Some(theme.button_fill),
        },
        Tone::Secondary => ToneColors {
            fill: Some(theme.bg_panel),
            text: theme.text_primary,
            border: Some(theme.border_secondary),
        },
        Tone::Danger => ToneColors {
            fill: Some(theme.bg_panel),
            text: theme.text_error,
            border: Some(theme.text_error),
        },
        Tone::Ghost => ToneColors {
            fill: None,
            text: theme.text_secondary,
            border: None,
        },
    }
}

pub fn button(
    id: impl Into<ElementId>,
    label: impl Into<SharedString>,
    tone: Tone,
    theme: &Theme,
) -> Stateful<Div> {
    let colors = tone_colors(tone, theme);
    let base = div()
        .id(id.into())
        .flex_none()
        .px(px(10.0))
        .py(px(4.0))
        .rounded(px(6.0))
        .text_sm()
        .text_color(color(colors.text))
        .cursor_pointer()
        .child(label.into());
    let base = match colors.fill {
        Some(fill) => base.bg(color(fill)),
        None => base,
    };
    match colors.border {
        Some(border) => base.border_1().border_color(color(border)),
        None => base,
    }
}

pub fn action_button(
    button: Stateful<Div>,
    enabled: bool,
    on_click: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
) -> Stateful<Div> {
    if enabled {
        button.on_click(on_click)
    } else {
        button.opacity(0.5).cursor_default()
    }
}

pub fn panel(theme: &Theme) -> Div {
    div()
        .flex()
        .flex_col()
        .gap(px(8.0))
        .p(px(12.0))
        .rounded(px(8.0))
        .border_1()
        .border_color(color(theme.border_primary))
        .bg(color(theme.bg_panel))
}

pub fn section_header(text: impl Into<SharedString>) -> Div {
    div()
        .font_weight(FontWeight::SEMIBOLD)
        .text_base()
        .child(text.into())
}

pub fn chip(text: impl Into<SharedString>, theme: &Theme) -> Div {
    div()
        .flex_none()
        .px(px(6.0))
        .py(px(1.0))
        .rounded(px(10.0))
        .border_1()
        .border_color(color(theme.border_secondary))
        .text_xs()
        .text_color(color(theme.text_secondary))
        .child(text.into())
}

pub fn muted(text: impl Into<SharedString>, theme: &Theme) -> Div {
    div()
        .text_sm()
        .text_color(color(theme.text_secondary))
        .child(text.into())
}

pub fn selectable_text(
    id: impl Into<ElementId>,
    text: impl Into<SharedString>,
    text_color: u32,
) -> Div {
    div()
        .text_sm()
        .text_color(color(text_color))
        .child(SelectableText::new(id, text))
}

pub fn progress_bar(
    id: impl Into<ElementId>,
    fraction: f32,
    label: impl Into<SharedString>,
    theme: &Theme,
) -> impl IntoElement {
    let fraction = if fraction.is_finite() {
        fraction.clamp(0.0, 1.0)
    } else {
        0.0
    };
    Progress::new(id)
        .value(fraction * 100.0)
        .accessibility_label(label)
        .debug_selector(|| "progress-track".into())
        .h(px(6.0))
        .w_full()
        .rounded(px(3.0))
        .bg(color(theme.progress_track))
        .child(
            div()
                .debug_selector(|| "progress-fill".into())
                .h_full()
                .w(relative(fraction))
                .rounded(px(3.0))
                .bg(color(theme.progress_fill)),
        )
}

pub fn checkbox_row(
    id: impl Into<ElementId>,
    label: impl Into<SharedString>,
    checked: bool,
    theme: &Theme,
    on_change: impl Fn(bool, &mut Window, &mut App) + 'static,
) -> impl IntoElement {
    let label = label.into();
    Checkbox::new(id)
        .checked(checked)
        .accessibility_label(label.clone())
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
}
