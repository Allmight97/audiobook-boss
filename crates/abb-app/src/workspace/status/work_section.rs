use abb_engine::work_runtime::{OperationSnapshot, WorkOperationsSnapshot};
use gpui::{div, prelude::*, px, AnyElement, Context, FontWeight, SharedString};

use super::panel::StatusAndWorkPanel;
use super::stage_label;
use super::timing::{
    child_status_text, operation_eta, operation_progress_text, operation_status_text,
};
use crate::theme::{color, Theme};
use crate::ui::{
    action_button, button, compact, muted, panel, progress_bar, section_header, selectable_text,
    Tone, BODY_TEXT, LABEL_TEXT,
};

fn title_and_status(op: &OperationSnapshot, theme: &Theme) -> gpui::Div {
    div()
        .flex_1()
        .min_w(px(0.0))
        .flex()
        .flex_row()
        .items_center()
        .gap(px(8.0))
        .child(
            div()
                .flex_1()
                .min_w(px(0.0))
                .overflow_hidden()
                .text_ellipsis()
                .whitespace_nowrap()
                .text_size(px(BODY_TEXT))
                .font_weight(FontWeight::SEMIBOLD)
                .child(SharedString::from(op.title.clone())),
        )
        .child(
            div()
                .debug_selector(|| "work-status".into())
                .text_size(px(LABEL_TEXT))
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(color(theme.text_secondary))
                .child(SharedString::from(operation_status_text(op))),
        )
}

fn progress_row(index: usize, op: &OperationSnapshot, eta_shown: bool, theme: &Theme) -> gpui::Div {
    div()
        .flex()
        .flex_row()
        .items_center()
        .gap(px(10.0))
        .child(div().flex_1().child(progress_bar(
            ("work-progress", index),
            op.progress.percentage / 100.0,
            format!("{} progress", op.title),
            theme,
        )))
        .child(
            muted(operation_progress_text(op), theme)
                .flex_none()
                .debug_selector(move || {
                    if eta_shown {
                        "work-eta".into()
                    } else {
                        "work-progress-value".into()
                    }
                }),
        )
}

fn operation_row(
    view: &StatusAndWorkPanel,
    index: usize,
    op: &OperationSnapshot,
    theme: &Theme,
    cx: &Context<StatusAndWorkPanel>,
) -> AnyElement {
    let op_id = op.operation_id.clone();
    let expanded = view.is_op_expanded(&op_id);
    let can_cancel = op.cancellable && !op.state.is_finished();
    let message = if op.progress.message.is_empty() {
        stage_label(op.progress.stage).to_string()
    } else {
        op.progress.message.clone()
    };
    let toggle_id = op_id.clone();
    let cancel_id = op_id.clone();
    let has_details = !op.children.is_empty() || !op.log_tail.is_empty();
    let cancel = can_cancel.then(|| {
        action_button(
            compact(button(
                ("cancel-work", index),
                "Cancel",
                Tone::Danger,
                theme,
            ))
            .debug_selector(|| "cancel-work".into()),
            true,
            cx.listener(move |view, _, _, cx| view.cancel_work(cancel_id.clone(), None, cx)),
        )
    });
    let details_toggle = has_details.then(|| {
        action_button(
            compact(button(
                ("work-details", index),
                if expanded { "Hide" } else { "Details" },
                Tone::Ghost,
                theme,
            ))
            .debug_selector(|| "work-details-toggle".into()),
            true,
            cx.listener(move |view, _, _, cx| view.toggle_op(toggle_id.clone(), cx)),
        )
    });
    let eta_shown = operation_eta(op).is_some();
    div()
        .debug_selector(|| "work-row".into())
        .flex()
        .flex_col()
        .gap(px(4.0))
        .p(px(10.0))
        .rounded(px(8.0))
        .border_1()
        .border_color(color(theme.border_primary))
        .bg(color(theme.bg_inset))
        .child(
            div()
                .flex()
                .flex_row()
                .items_center()
                .gap(px(8.0))
                .child(title_and_status(op, theme))
                .children(details_toggle)
                .children(cancel),
        )
        .child(progress_row(index, op, eta_shown, theme))
        .child(
            muted(message, theme)
                .overflow_hidden()
                .text_ellipsis()
                .whitespace_nowrap(),
        )
        .children(expanded.then(|| {
            div()
                .debug_selector(|| "work-details-panel".into())
                .pl(px(12.0))
                .flex()
                .flex_col()
                .gap(px(2.0))
                .children(op.children.iter().map(|child| {
                    muted(
                        format!("{} · {}", child.label, child_status_text(child)),
                        theme,
                    )
                }))
                .children(op.log_tail.iter().enumerate().map(|(log_index, entry)| {
                    selectable_text(
                        ("work-log", index * 64 + log_index),
                        entry.message.clone(),
                        theme.text_secondary,
                    )
                }))
        }))
        .into_any_element()
}

pub(super) fn render(
    view: &StatusAndWorkPanel,
    work: &WorkOperationsSnapshot,
    theme: &Theme,
    cx: &Context<StatusAndWorkPanel>,
) -> AnyElement {
    let ordered: Vec<&OperationSnapshot> = work
        .order
        .iter()
        .filter_map(|id| work.operations.iter().find(|op| &op.operation_id == id))
        .collect();
    let count = ordered.len();
    let card = panel(theme).debug_selector(|| "work-center".into()).child(
        div()
            .flex()
            .flex_row()
            .items_baseline()
            .gap(px(8.0))
            .child(section_header("Work Center"))
            .child(muted(
                format!("{count} operation{}", if count == 1 { "" } else { "s" }),
                theme,
            )),
    );
    if ordered.is_empty() {
        return panel(theme)
            .debug_selector(|| "work-center".into())
            .flex_row()
            .items_baseline()
            .gap(px(10.0))
            .child(section_header("Work Center"))
            .child(muted("No background work.", theme))
            .into_any_element();
    }
    card.children(
        ordered
            .into_iter()
            .enumerate()
            .map(|(index, op)| operation_row(view, index, op, theme, cx)),
    )
    .into_any_element()
}
