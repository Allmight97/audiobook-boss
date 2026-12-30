pub mod cover_cache;
pub mod dialog;
pub mod dropdown;
pub mod info_tip;
pub mod menu;
pub mod press;
pub mod scroll;
pub mod split_button;
pub mod text_field;

use std::hash::{DefaultHasher, Hash as _, Hasher as _};
use std::panic::Location;

use gpui::{
    deferred, div, linear_color_stop, linear_gradient, point, prelude::*, px, relative, Anchored,
    AnyElement, App, Background, BoxShadow, ClickEvent, Div, Element, ElementId, FontWeight,
    IntoElement, Role, SharedString, Stateful, StyleRefinement, Text, Window,
};
use gpui_base::{A11yDisabledExt as _, Button, Checkbox, CheckboxState, Progress, SelectableText};

use self::press::pressable;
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
        return named(id, label)
            .disabled(true)
            .bg(color(theme.button_disabled_fill))
            .border_1()
            .border_color(color(theme.button_disabled_border))
            .text_color(color(theme.button_disabled_text))
            .cursor_default();
    }
    pressable(button(id, label, tone, theme))
}

fn named(id: impl Into<ElementId>, label: impl Into<SharedString>) -> Button {
    let (id, label) = (id.into(), label.into());
    shape(Button::new(id.clone()))
        .accessibility_id(id.to_string())
        .accessibility_label(label.clone())
        .child(label)
}

pub fn icon_button(
    id: impl Into<ElementId>,
    glyph: &'static str,
    name: impl Into<SharedString>,
    tone: Tone,
    theme: &Theme,
) -> Button {
    button(id, glyph, tone, theme).accessibility_label(name)
}

#[track_caller]
pub fn said(text: impl Into<SharedString>) -> Text {
    let text = text.into();
    let mut hasher = DefaultHasher::new();
    Location::caller().hash(&mut hasher);
    text.hash(&mut hasher);
    Text::new(ElementId::Integer(hasher.finish()), text)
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
    let base = focus_ring(named(id, label), side, theme)
        .text_color(color(colors.text))
        .cursor_pointer();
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

fn semantic(element: Stateful<Div>, role: Role, name: impl Into<SharedString>) -> Stateful<Div> {
    let id = Element::id(&element);
    element
        .role(role)
        .aria_label(name)
        .when_some(id, |element, id| element.accessibility_id(id.to_string()))
}

pub fn row_control(
    element: Stateful<Div>,
    id: String,
    name: impl Into<SharedString>,
    enabled: bool,
    theme: &Theme,
) -> AnyElement {
    let element = semantic(element, Role::Button, name).accessibility_id(id);
    if enabled {
        reachable(element, theme)
    } else {
        element.a11y_disabled(true).into_any_element()
    }
}

fn reachable(element: Stateful<Div>, theme: &Theme) -> AnyElement {
    focus_ring(pressable(element).tab_index(0), Ring::Inside, theme)
        .a11y_disabled(false)
        .into_any_element()
}

pub fn modal(
    element: Stateful<Div>,
    id: &'static str,
    name: impl Into<SharedString>,
) -> Stateful<Div> {
    element
        .role(Role::Dialog)
        .accessibility_id(id)
        .aria_label(name)
        .a11y_synthetic_children(|dialog| dialog.parent_node().set_modal())
}

pub fn named_notice(
    element: Stateful<Div>,
    id: &'static str,
    name: impl Into<SharedString>,
) -> Stateful<Div> {
    element
        .role(Role::Status)
        .accessibility_id(id)
        .aria_label(name)
}

pub fn focusable(
    element: Stateful<Div>,
    role: Role,
    name: impl Into<SharedString>,
    theme: &Theme,
) -> AnyElement {
    reachable(semantic(element, role, name), theme)
}

pub fn inert(element: Stateful<Div>, role: Role, name: impl Into<SharedString>) -> AnyElement {
    semantic(element, role, name)
        .a11y_disabled(true)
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
        pressable(button).on_click(on_click)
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

pub fn said_for(key: impl Into<ElementId>, text: impl Into<SharedString>) -> Text {
    Text::new(key.into(), text.into())
}

#[track_caller]
pub fn section_header(text: impl Into<SharedString>) -> Div {
    div()
        .font_weight(FontWeight::SEMIBOLD)
        .text_size(px(15.0))
        .child(said(text))
}

#[track_caller]
pub fn title_header(text: impl Into<SharedString>) -> Div {
    div()
        .font_weight(FontWeight::BOLD)
        .text_size(px(18.0))
        .whitespace_nowrap()
        .child(said(text))
}

#[track_caller]
pub fn field_label(text: impl Into<SharedString>, theme: &Theme) -> Div {
    div()
        .text_size(px(LABEL_TEXT))
        .font_weight(FontWeight::MEDIUM)
        .text_color(color(theme.text_secondary))
        .whitespace_nowrap()
        .child(said(text))
}

#[track_caller]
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
        .child(said(text))
}

#[track_caller]
pub fn tinted_chip(text: impl Into<SharedString>, tint: u32) -> Div {
    div()
        .flex_none()
        .px(px(8.0))
        .py(px(1.0))
        .rounded_full()
        .border_1()
        .border_color(color(tint))
        .text_xs()
        .font_weight(FontWeight::SEMIBOLD)
        .text_color(color(tint))
        .child(said(text))
}

#[track_caller]
pub fn muted(text: impl Into<SharedString>, theme: &Theme) -> Div {
    div()
        .text_size(px(LABEL_TEXT))
        .text_color(color(theme.text_muted))
        .child(said(text))
}

pub fn selectable_text(
    id: impl Into<ElementId>,
    text: impl Into<SharedString>,
    text_color: u32,
) -> Stateful<Div> {
    let (id, text) = (id.into(), text.into());
    div()
        .id(ElementId::from((id.clone(), "readable")))
        .role(Role::Label)
        .aria_value(text.clone())
        .text_sm()
        .text_color(color(text_color))
        .child(SelectableText::new(id, text))
}

const CROWDED_SEGMENTS: usize = 40;

#[derive(Clone, Copy)]
pub struct Segment {
    pub fraction: f32,
    pub fill: u32,
}

pub fn progress_bar(
    id: impl Into<ElementId>,
    fraction: f32,
    label: impl Into<SharedString>,
    theme: &Theme,
) -> impl IntoElement {
    let whole = Segment {
        fraction,
        fill: theme.progress_fill,
    };
    segmented_progress(id, fraction, label, &[whole], theme)
}

pub fn segmented_progress(
    id: impl Into<ElementId>,
    fraction: f32,
    label: impl Into<SharedString>,
    segments: &[Segment],
    theme: &Theme,
) -> impl IntoElement {
    let gap = if segments.len() > CROWDED_SEGMENTS {
        1.0
    } else {
        2.0
    };
    Progress::new(id)
        .value(part(fraction) * 100.0)
        .accessibility_label(label)
        .flex()
        .flex_row()
        .gap(px(gap))
        .h(px(6.0))
        .w_full()
        .children(segments.iter().map(|segment| {
            div()
                .debug_selector(|| "progress-track".into())
                .flex_1()
                .h_full()
                .rounded_full()
                .bg(color(theme.progress_track))
                .child(
                    div()
                        .debug_selector(|| "progress-fill".into())
                        .h_full()
                        .w(relative(part(segment.fraction)))
                        .rounded_full()
                        .bg(color(segment.fill)),
                )
        }))
}

fn part(fraction: f32) -> f32 {
    if fraction.is_finite() {
        fraction.clamp(0.0, 1.0)
    } else {
        0.0
    }
}

pub fn checkbox_row(
    id: impl Into<ElementId>,
    label: impl Into<SharedString>,
    checked: bool,
    theme: &Theme,
    on_change: impl Fn(bool, &mut Window, &mut App) + 'static,
) -> impl IntoElement {
    let label = label.into();
    let id = id.into();
    let name = id.to_string();
    focus_ring(pressable(Checkbox::new(id)), Ring::Inside, theme)
        .accessibility_id(name)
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
