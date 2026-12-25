use abb_engine::app_settings::SettingsSnapshot;
use abb_engine::session::{export_cover, OutputSnapshot, SessionIntent, SubmissionStatus};
use abb_engine::work_runtime::{
    ChildJobSnapshot, ChildJobStatus, OperationId, OperationSnapshot, TitleCancel,
    WorkOperationsSnapshot, WorkProgressStage,
};
use gpui::{div, prelude::*, px, AnyElement, Context, SharedString};

use super::panel::StatusAndWorkPanel;
use super::timing::{child_status_text, operation_eta};
use super::{operation_message, stage_label};
use crate::theme::{color, Theme};
use crate::ui::cover_cache::cover_thumb;
use crate::ui::{
    action_button, button, chip, compact, muted, panel, progress_bar, said, styled_button, Tone,
    BODY_TEXT, LABEL_TEXT,
};
use crate::workspace::text::submission_text;

pub(super) fn child_cancellable(status: &ChildJobStatus) -> bool {
    matches!(
        status,
        ChildJobStatus::Queued {
            cancel: TitleCancel::Offered,
            ..
        } | ChildJobStatus::Running {
            cancel: TitleCancel::Offered,
            ..
        }
    )
}

fn active_chip_label(op: &OperationSnapshot) -> Option<String> {
    let running = op.counts.running;
    if running == 0 {
        return None;
    }
    let mut stages = op
        .children
        .iter()
        .filter(|child| matches!(child.status, ChildJobStatus::Running { .. }))
        .map(|child| child.progress.stage);
    let activity = match stages.next() {
        Some(stage)
            if stages.all(|other| other == stage)
                && !matches!(
                    stage,
                    WorkProgressStage::Complete
                        | WorkProgressStage::Failed
                        | WorkProgressStage::Cancelled
                ) =>
        {
            stage_label(stage).to_lowercase()
        }
        Some(_) | None => "running".to_string(),
    };
    Some(format!("{running} {activity}"))
}

fn queue_chips(
    op: &OperationSnapshot,
    expanded: bool,
    theme: &Theme,
    cx: &Context<StatusAndWorkPanel>,
) -> AnyElement {
    let counts = &op.counts;
    let complete = counts.completed + counts.skipped;
    div()
        .flex()
        .flex_row()
        .flex_wrap()
        .items_center()
        .justify_between()
        .gap(px(6.0))
        .child(
            div()
                .flex()
                .flex_row()
                .flex_wrap()
                .gap(px(6.0))
                .children(active_chip_label(op).map(|label| chip(label, theme)))
                .children(
                    (counts.queued > 0).then(|| chip(format!("{} queued", counts.queued), theme)),
                )
                .children((complete > 0).then(|| chip(format!("{complete} complete"), theme)))
                .children(
                    (counts.failed > 0).then(|| chip(format!("{} failed", counts.failed), theme)),
                )
                .children(
                    (counts.cancelled > 0)
                        .then(|| chip(format!("{} cancelled", counts.cancelled), theme)),
                ),
        )
        .child(action_button(
            button(
                "queue-toggle",
                if expanded { "Hide queue" } else { "View queue" },
                Tone::Ghost,
                theme,
            )
            .aria_expanded(expanded)
            .debug_selector(|| "queue-toggle".into()),
            true,
            cx.listener(|view, _, _, cx| view.toggle_queue(cx)),
        ))
        .into_any_element()
}

fn child_row(
    op_id: &OperationId,
    index: usize,
    child: &ChildJobSnapshot,
    is_preview: bool,
    theme: &Theme,
    cx: &Context<StatusAndWorkPanel>,
) -> AnyElement {
    let op_id = op_id.clone();
    let child_id = child.child_job_id.clone();
    let can_cancel = child_cancellable(&child.status);
    let cancel = cx.listener(move |view, _, _, cx| {
        if is_preview {
            view.cancel_preview(op_id.as_str().to_string(), Some(child_id.clone()), cx);
        } else {
            view.cancel_work(op_id.clone(), Some(child_id.clone()), cx);
        }
    });
    div()
        .id(SharedString::from(child.child_job_id.clone()))
        .flex_none()
        .debug_selector(|| "queue-job-row".into())
        .flex()
        .flex_row()
        .items_center()
        .justify_between()
        .gap(px(8.0))
        .child(
            div()
                .flex_1()
                .min_w(px(0.0))
                .truncate()
                .text_sm()
                .child(said(child.label.clone())),
        )
        .child(muted(child_status_text(child), theme))
        .child(action_button(
            compact(button(
                ("cancel-queue-child", index),
                "Cancel",
                Tone::Danger,
                theme,
            ))
            .accessibility_label(format!("Cancel {}", child.label)),
            can_cancel,
            cancel,
        ))
        .into_any_element()
}

fn step_is_error(submission: &SubmissionStatus) -> bool {
    matches!(
        submission,
        SubmissionStatus::Refused { .. }
            | SubmissionStatus::Blocked { .. }
            | SubmissionStatus::Failed { .. }
    )
}

pub(super) struct StatusInput<'a> {
    pub output: &'a OutputSnapshot,
    pub work: &'a WorkOperationsSnapshot,
    pub settings: &'a SettingsSnapshot,
    pub cover_address: Option<&'a str>,
    pub cover_title: &'a str,
}

fn focused_operation<'a>(
    output: &'a OutputSnapshot,
    work: &'a WorkOperationsSnapshot,
) -> (Option<&'a OperationSnapshot>, bool) {
    let preview_op = output.preview_run.as_ref().map(|run| &run.operation);
    let active_work = work
        .order
        .iter()
        .filter_map(|id| work.operations.iter().find(|op| &op.operation_id == id))
        .find(|op| !op.state.is_finished());
    match (preview_op, active_work) {
        (Some(op), _) if !op.state.is_finished() => (Some(op), true),
        (_, Some(op)) => (Some(op), false),
        (Some(op), None) => (Some(op), true),
        (None, None) => (None, false),
    }
}

fn action_buttons(
    can_start: bool,
    cancel_target: Option<(OperationId, bool)>,
    theme: &Theme,
    cx: &Context<StatusAndWorkPanel>,
) -> AnyElement {
    let cancel_enabled = cancel_target.is_some();
    let cancel_action = cx.listener(move |view, _, _, cx| {
        if let Some((op_id, preview)) = cancel_target.clone() {
            if preview {
                view.cancel_preview(op_id.as_str().to_string(), None, cx);
            } else {
                view.cancel_work(op_id, None, cx);
            }
        }
    });
    div()
        .flex_none()
        .flex()
        .flex_row()
        .items_center()
        .gap(px(8.0))
        .child(
            styled_button(
                "start-processing",
                "Start Processing",
                Tone::Primary,
                can_start,
                theme,
            )
            .debug_selector(move || {
                if can_start {
                    "encode-enabled".into()
                } else {
                    "encode-disabled".into()
                }
            })
            .on_click(cx.listener(|view, _, _, cx| view.dispatch(SessionIntent::Submit, cx))),
        )
        .child(
            styled_button(
                "status-cancel",
                "Cancel",
                Tone::Secondary,
                cancel_enabled,
                theme,
            )
            .accessibility_label("Cancel processing")
            .on_click(cancel_action),
        )
        .into_any_element()
}

fn progress_header(pct: f32, status_text: String, eta: Option<String>, theme: &Theme) -> gpui::Div {
    div()
        .flex()
        .flex_row()
        .items_center()
        .justify_between()
        .gap(px(8.0))
        .text_size(px(LABEL_TEXT))
        .child(said(format!("Progress: {pct:.1}%")))
        .child(
            div()
                .flex()
                .flex_row()
                .gap(px(6.0))
                .font_weight(gpui::FontWeight::SEMIBOLD)
                .child(said(status_text))
                .children(eta.map(|eta| {
                    div()
                        .debug_selector(|| "status-eta".into())
                        .text_color(color(theme.text_muted))
                        .child(said(format!("· {eta}")))
                })),
        )
}

fn step_line(step_text: String, concurrency: String, theme: &Theme) -> gpui::Div {
    div()
        .flex()
        .flex_row()
        .items_center()
        .gap(px(10.0))
        .child(
            div()
                .flex_1()
                .min_w(px(0.0))
                .text_size(px(BODY_TEXT))
                .truncate()
                .child(said(step_text)),
        )
        .child(muted(concurrency, theme).flex_none())
}

fn working_cover(
    op: &OperationSnapshot,
    output: &OutputSnapshot,
    is_preview: bool,
) -> Option<(String, String)> {
    if is_preview {
        let address = output.preview_run.as_ref()?.cover.clone()?;
        return Some((address, op.title.clone()));
    }
    export_cover(op).map(|cover| (cover.address, cover.title))
}

pub(super) fn render(
    view: &StatusAndWorkPanel,
    input: StatusInput<'_>,
    theme: &Theme,
    cx: &mut Context<StatusAndWorkPanel>,
) -> AnyElement {
    let StatusInput {
        output,
        work,
        settings,
        cover_address,
        cover_title,
    } = input;
    let (focused_op, is_preview) = focused_operation(output, work);
    let pct = focused_op.map_or(0.0, |op| op.progress.percentage);
    let status_text = focused_op.map_or_else(
        || "Ready".to_string(),
        |op| stage_label(op.progress.stage).to_string(),
    );
    let eta = focused_op.and_then(operation_eta);
    let step_text = focused_op
        .map(operation_message)
        .unwrap_or_else(|| "Select files and press Start Processing.".to_string());
    let concurrency = if work.concurrency_locked {
        format!(
            "{} concurrent jobs (locked while running)",
            settings.concurrency.effective
        )
    } else {
        format!("{} concurrent jobs", settings.concurrency.effective)
    };
    let can_start = output.can_submit;
    let cancel_target = focused_op
        .filter(|op| op.cancellable && !op.state.is_finished())
        .map(|op| (op.operation_id.clone(), is_preview));
    let working_cover = focused_op.and_then(|op| working_cover(op, output, is_preview));
    let (thumb_address, thumb_title) = match &working_cover {
        Some((address, title)) => (Some(address.as_str()), title.as_str()),
        None => (cover_address, cover_title),
    };
    let has_children = focused_op.is_some_and(|op| !op.children.is_empty());
    let mut card = panel(theme).debug_selector(|| "status-panel".into()).child(
        div()
            .flex()
            .flex_row()
            .items_center()
            .gap(px(12.0))
            .child(cover_thumb(
                view.covers(),
                thumb_address,
                thumb_title,
                44.0,
                theme,
                cx,
            ))
            .child(
                div()
                    .flex_1()
                    .min_w(px(0.0))
                    .flex()
                    .flex_col()
                    .gap(px(4.0))
                    .child(progress_header(pct, status_text, eta, theme))
                    .child(progress_bar(
                        "status-progress",
                        pct / 100.0,
                        "Progress",
                        theme,
                    ))
                    .child(step_line(step_text, concurrency, theme)),
            )
            .child(action_buttons(can_start, cancel_target, theme, cx)),
    );
    if let Some(submission) = output.submission.as_ref() {
        let tone = if step_is_error(submission) {
            theme.text_error
        } else {
            theme.text_secondary
        };
        card = card.child(
            div()
                .debug_selector(|| "submission-status".into())
                .text_sm()
                .text_color(color(tone))
                .child(said(submission_text(submission))),
        );
    }
    if let Some(op) = focused_op.filter(|_| has_children) {
        card = card.child(queue_chips(op, view.queue_expanded(), theme, cx));
        if view.queue_expanded() {
            card = card.child(crate::ui::scroll::scroll_y(
                "work-queue",
                div().flex().flex_col().max_h(px(144.)).children(
                    op.children.iter().enumerate().map(|(index, child)| {
                        child_row(&op.operation_id, index, child, is_preview, theme, cx)
                    }),
                ),
                theme,
            ));
        }
    }
    card.into_any_element()
}
