use gpui::{
    div, prelude::*, px, AnyElement, App, ClickEvent, Div, FontWeight, Role, SharedString,
    Stateful, Window,
};

use super::job::Standing;
use crate::theme::{color, Theme};
use crate::ui::{
    action_button, button, compact, said, said_for, segmented_progress, Segment, Tone, BODY_TEXT,
    LABEL_TEXT,
};

pub(super) const MARK_WIDTH: f32 = 16.0;
pub(super) const COVER_SIZE: f32 = 32.0;

pub(super) fn tint(standing: Standing, theme: &Theme) -> u32 {
    match standing {
        Standing::Failed => theme.text_error,
        Standing::Running => theme.progress_fill,
        Standing::Warned => theme.text_warning,
        Standing::Done => theme.text_success,
        Standing::Waiting | Standing::Skipped | Standing::Cancelled => theme.text_muted,
    }
}

pub(super) fn mark(standing: Standing, theme: &Theme) -> Div {
    let glyph = match standing {
        Standing::Failed => "✗",
        Standing::Running => "▶",
        Standing::Warned => "!",
        Standing::Waiting => "○",
        Standing::Done => "✓",
        Standing::Skipped | Standing::Cancelled => "–",
    };
    div()
        .flex_none()
        .w(px(MARK_WIDTH))
        .flex()
        .justify_center()
        .text_size(px(LABEL_TEXT))
        .font_weight(FontWeight::BOLD)
        .text_color(color(tint(standing, theme)))
        .child(glyph)
}

pub(super) fn row() -> Div {
    div()
        .flex()
        .flex_row()
        .items_center()
        .gap(px(8.0))
        .min_h(px(26.0))
}

pub(super) fn strong(text: String) -> Div {
    div()
        .min_w(px(0.0))
        .truncate()
        .text_size(px(BODY_TEXT))
        .font_weight(FontWeight::SEMIBOLD)
        .child(said(text))
}

pub(super) fn small(id: String, text: String, theme: &Theme) -> Div {
    div()
        .flex_none()
        .text_size(px(LABEL_TEXT))
        .text_color(color(theme.text_muted))
        .child(said_for(SharedString::from(id), text))
}

pub(super) fn frame(id: String, name: String, failed: bool, theme: &Theme) -> Stateful<Div> {
    let border = if failed {
        theme.text_error
    } else {
        theme.border_primary
    };
    div()
        .id(SharedString::from(id))
        .role(Role::Group)
        .aria_label(name)
        .flex_none()
        .flex()
        .flex_col()
        .gap(px(4.0))
        .px(px(8.0))
        .py(px(5.0))
        .rounded(px(8.0))
        .border_1()
        .border_color(color(border))
        .bg(color(theme.bg_inset))
}

pub(super) struct Working {
    pub(super) id: String,
    pub(super) name: String,
    pub(super) activity: String,
    pub(super) amount: String,
    pub(super) percentage: f32,
    pub(super) segments: Vec<Segment>,
}

pub(super) fn working(work: Working, theme: &Theme) -> AnyElement {
    let id = |part: &str| format!("{}-{part}", work.id);
    let words = div()
        .flex()
        .flex_row()
        .items_baseline()
        .gap(px(8.0))
        .child(strong(work.name.clone()))
        .child(
            small(id("activity"), work.activity, theme).debug_selector(|| "work-activity".into()),
        )
        .child(div().flex_1())
        .child(small(id("percent"), work.amount, theme).debug_selector(|| "work-percent".into()));
    div()
        .flex_1()
        .min_w(px(0.0))
        .flex()
        .flex_col()
        .gap(px(5.0))
        .child(words)
        .child(segmented_progress(
            SharedString::from(id("progress")),
            work.percentage / 100.0,
            format!("{} progress", work.name),
            &work.segments,
            theme,
        ))
        .into_any_element()
}

pub(super) struct RowAction {
    pub(super) id: String,
    pub(super) label: &'static str,
    pub(super) name: String,
    pub(super) tone: Tone,
    pub(super) selector: &'static str,
}

pub(super) fn row_action(
    action: RowAction,
    theme: &Theme,
    press: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
) -> AnyElement {
    let shape = button(
        SharedString::from(action.id),
        action.label,
        action.tone,
        theme,
    );
    action_button(
        compact(shape)
            .accessibility_label(action.name)
            .debug_selector(move || action.selector.into()),
        true,
        press,
    )
    .into_any_element()
}
