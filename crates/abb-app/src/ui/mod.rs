pub mod cover_cache;
pub mod dialog;
pub mod dropdown;
pub mod info_tip;
pub mod menu;
pub mod scroll;
pub mod split_button;
pub mod text_field;

use gpui::{
    deferred, div, linear_color_stop, linear_gradient, point, prelude::*, px, relative, Anchored,
    AnyElement, App, Background, BoxShadow, ClickEvent, Div, ElementId, FontWeight, IntoElement,
    SharedString, Stateful, StyleRefinement, Window,
};
use gpui_base::{A11yDisabledExt as _, Button, Checkbox, CheckboxState, Progress, SelectableText};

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

pub const BUTTON_TEXT: f32 = 13.0;
pub const LABEL_TEXT: f32 = 12.0;
pub const BODY_TEXT: f32 = 13.0;
pub const LINE_HEIGHT: f32 = 1.25;

pub fn base_text<E: Styled>(mut element: E, theme: &Theme) -> E {
    let text = element.text_style();
    text.line_height.get_or_insert(relative(LINE_HEIGHT));
    text.color.get_or_insert(color(theme.text_primary).into());
    element
}

pub enum Layer {
    Sheet,
    Dialog,
    Popup(Anchored),
}

#[expect(
    clippy::disallowed_methods,
    reason = "the one place ABB defers drawing; it gives the overlay its own base text style"
)]
pub fn overlay<E: Styled + IntoElement + 'static>(
    content: E,
    layer: Layer,
    theme: &Theme,
) -> impl IntoElement {
    let content = base_text(content, theme);
    let (content, priority) = match layer {
        Layer::Sheet => (content.into_any_element(), 0),
        Layer::Dialog => (content.into_any_element(), 1),
        Layer::Popup(anchor) => (anchor.child(content).into_any_element(), 2),
    };
    deferred(content).with_priority(priority)
}

fn tone_colors(tone: Tone, theme: &Theme) -> ToneColors {
    match tone {
        Tone::Primary => ToneColors {
            fill: Some(theme.button_fill),
            text: theme.text_inverse,
            border: Some(theme.button_fill),
        },
        Tone::Secondary => ToneColors {
            fill: Some(theme.button_secondary),
            text: theme.text_secondary,
            border: Some(theme.border_secondary),
        },
        Tone::Danger => ToneColors {
            fill: None,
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

pub fn primary_gradient(theme: &Theme) -> Background {
    linear_gradient(
        135.0,
        linear_color_stop(color(theme.button_fill), 0.0),
        linear_color_stop(color(theme.accent), 1.0),
    )
}

pub fn primary_hover_gradient(theme: &Theme) -> Background {
    linear_gradient(
        135.0,
        linear_color_stop(color(theme.accent), 0.0),
        linear_color_stop(color(theme.accent_hover), 1.0),
    )
}

pub fn styled_button(
    id: impl Into<ElementId>,
    label: impl Into<SharedString>,
    tone: Tone,
    enabled: bool,
    theme: &Theme,
) -> Button {
    if !enabled {
        return shape(Button::new(id))
            .disabled(true)
            .bg(color(theme.button_disabled_fill))
            .border_1()
            .border_color(color(theme.button_disabled_border))
            .text_color(color(theme.button_disabled_text))
            .cursor_default()
            .child(label.into());
    }
    button(id, label, tone, theme)
}

pub fn bind_click(
    button: Button,
    enabled: bool,
    on_click: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
) -> Button {
    if enabled {
        button.on_click(on_click)
    } else {
        button
    }
}

pub fn button(
    id: impl Into<ElementId>,
    label: impl Into<SharedString>,
    tone: Tone,
    theme: &Theme,
) -> Button {
    let colors = tone_colors(tone, theme);
    let hover = match tone {
        Tone::Primary => theme.accent,
        Tone::Secondary => theme.button_secondary_hover,
        Tone::Danger | Tone::Ghost => theme.bg_hover,
    };
    let hover_text = match tone {
        Tone::Secondary => Some(theme.text_primary),
        Tone::Primary | Tone::Danger | Tone::Ghost => None,
    };
    let side = if colors.fill.is_some() {
        Ring::Outside
    } else {
        Ring::Inside
    };
    let base = focus_ring(shape(Button::new(id)), side, theme)
        .text_color(color(colors.text))
        .cursor_pointer()
        .child(label.into());
    let base = match tone {
        Tone::Primary => base.bg(primary_gradient(theme)).shadow_sm(),
        Tone::Secondary | Tone::Danger | Tone::Ghost => match colors.fill {
            Some(fill) => base.bg(color(fill)),
            None => base,
        },
    };
    let base = match colors.border {
        Some(border) => base.border_1().border_color(color(border)),
        None => base,
    };
    let theme = *theme;
    base.hover(move |style| match tone {
        Tone::Primary => style.bg(primary_hover_gradient(&theme)),
        Tone::Secondary | Tone::Danger | Tone::Ghost => {
            let style = style.bg(color(hover));
            match hover_text {
                Some(text) => style.text_color(color(text)),
                None => style,
            }
        }
    })
}

fn shape(button: Button) -> Button {
    button
        .flex_none()
        .h(px(28.0))
        .px(px(14.0))
        .rounded_full()
        .text_size(px(BUTTON_TEXT))
        .font_weight(FontWeight::SEMIBOLD)
        .whitespace_nowrap()
}

#[derive(Clone, Copy)]
pub enum Ring {
    Outside,
    Inside,
}

pub fn ring(theme: &Theme, side: Ring) -> Vec<BoxShadow> {
    vec![BoxShadow {
        color: color(theme.border_focus).into(),
        offset: point(px(0.0), px(0.0)),
        blur_radius: px(0.0),
        spread_radius: px(2.0),
        inset: matches!(side, Ring::Inside),
    }]
}

pub fn focus_ring<E: InteractiveElement>(element: E, side: Ring, theme: &Theme) -> E {
    let ring = ring(theme, side);
    element.focus_visible(move |style: StyleRefinement| style.shadow(ring))
}

pub fn focusable(element: Stateful<Div>, theme: &Theme) -> AnyElement {
    focus_ring(element.tab_index(0), Ring::Inside, theme)
        .a11y_disabled(false)
        .into_any_element()
}

pub fn compact(button: Button) -> Button {
    button.h(px(24.0)).px(px(10.0)).text_size(px(LABEL_TEXT))
}

pub fn action_button(
    button: Button,
    enabled: bool,
    on_click: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
) -> Button {
    if enabled {
        button.on_click(on_click)
    } else {
        button
            .disabled(true)
            .opacity(0.4)
            .cursor_default()
            .shadow_none()
    }
}

pub fn panel(theme: &Theme) -> Div {
    base_text(div(), theme)
        .flex()
        .flex_col()
        .gap(px(8.0))
        .p(px(12.0))
        .rounded(px(10.0))
        .border_1()
        .border_color(color(theme.border_primary))
        .bg(color(theme.bg_panel))
        .shadow_sm()
}

pub fn inset(theme: &Theme) -> Div {
    div()
        .flex()
        .flex_col()
        .gap(px(6.0))
        .p(px(10.0))
        .rounded(px(8.0))
        .border_1()
        .border_color(color(theme.border_primary))
        .bg(color(theme.bg_inset))
}

pub fn section_header(text: impl Into<SharedString>) -> Div {
    div()
        .font_weight(FontWeight::SEMIBOLD)
        .text_size(px(15.0))
        .child(text.into())
}

pub fn title_header(text: impl Into<SharedString>) -> Div {
    div()
        .font_weight(FontWeight::BOLD)
        .text_size(px(18.0))
        .whitespace_nowrap()
        .child(text.into())
}

pub fn field_label(text: impl Into<SharedString>, theme: &Theme) -> Div {
    div()
        .text_size(px(LABEL_TEXT))
        .font_weight(FontWeight::MEDIUM)
        .text_color(color(theme.text_secondary))
        .whitespace_nowrap()
        .child(text.into())
}

pub fn chip(text: impl Into<SharedString>, theme: &Theme) -> Div {
    div()
        .flex_none()
        .px(px(8.0))
        .py(px(2.0))
        .rounded_full()
        .bg(color(theme.bg_input))
        .text_xs()
        .font_weight(FontWeight::SEMIBOLD)
        .text_color(color(theme.text_secondary))
        .child(text.into())
}

pub fn muted(text: impl Into<SharedString>, theme: &Theme) -> Div {
    div()
        .text_size(px(LABEL_TEXT))
        .text_color(color(theme.text_muted))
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
        .rounded_full()
        .bg(color(theme.progress_track))
        .child(
            div()
                .debug_selector(|| "progress-fill".into())
                .h_full()
                .w(relative(fraction))
                .rounded_full()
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
    focus_ring(Checkbox::new(id), Ring::Inside, theme)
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
        .child(check_box(checked, theme))
        .child(div().text_size(px(BODY_TEXT)).child(label))
}

pub fn check_box(checked: bool, theme: &Theme) -> Div {
    let (fill, border) = if checked {
        (theme.button_fill, theme.button_fill)
    } else {
        (theme.bg_input, theme.border_secondary)
    };
    div()
        .size(px(15.0))
        .flex_none()
        .flex()
        .items_center()
        .justify_center()
        .rounded(px(4.0))
        .border_1()
        .border_color(color(border))
        .bg(color(fill))
        .text_xs()
        .text_color(color(theme.text_inverse))
        .child(if checked { "✓" } else { "" })
}

#[cfg(test)]
#[path = "keyboard_tests.rs"]
mod keyboard_tests;
