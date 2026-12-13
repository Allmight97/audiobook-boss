use abb_engine::work_runtime::{OperationSnapshot, WorkOperationsSnapshot};
use gpui::{div, prelude::*, px, AnyElement, Context, SharedString};

use super::panel::StatusAndWorkPanel;
use super::stage_label;
use super::status_section::child_status_label;
use crate::theme::{color, Theme};
use crate::ui::{
    action_button, button, muted, panel, progress_bar, section_header, selectable_text, Tone,
};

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
            button(("cancel-work", index), "Cancel", Tone::Danger, theme)
                .debug_selector(|| "cancel-work".into()),
            true,
            cx.listener(move |view, _, _, cx| view.cancel_work(cancel_id.clone(), None, cx)),
        )
    });
    let details_toggle = has_details.then(|| {
        action_button(
            button(
                ("work-details", index),
                if expanded { "Hide" } else { "Details" },
                Tone::Ghost,
                theme,
            )
            .debug_selector(|| "work-details-toggle".into()),
            true,
            cx.listener(move |view, _, _, cx| view.toggle_op(toggle_id.clone(), cx)),
        )
    });
    div()
        .debug_selector(|| "work-row".into())
        .flex()
        .flex_col()
        .gap(px(4.0))
        .child(
            div()
                .flex()
                .flex_row()
                .items_center()
                .gap(px(8.0))
                .child(div().flex_1().child(SharedString::from(op.title.clone())))
                .child(
                    div()
                        .text_sm()
                        .text_color(color(theme.text_secondary))
                        .child(SharedString::from(message)),
                )
                .children(details_toggle)
                .children(cancel),
        )
        .child(progress_bar(
            ("work-progress", index),
            op.progress.percentage / 100.0,
            format!("{} progress", op.title),
            theme,
        ))
        .children(expanded.then(|| {
            div()
                .debug_selector(|| "work-details-panel".into())
                .pl(px(12.0))
                .flex()
                .flex_col()
                .gap(px(2.0))
                .children(op.children.iter().map(|child| {
                    muted(
                        format!(
                            "{} · {} ({:.1}%)",
                            child.label,
                            child_status_label(&child.status),
                            child.progress.percentage
                        ),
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
    let card = panel(theme)
        .debug_selector(|| "work-center".into())
        .child(section_header("Work Center"));
    if ordered.is_empty() {
        return card
            .child(muted("No work running.", theme))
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
