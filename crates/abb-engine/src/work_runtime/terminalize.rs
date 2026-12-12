use super::stage_table::{finished_stage, for_result};
use super::state::push_operation_log;
use super::types::{FinishedStatus, OperationSnapshot, OperationState};
use abb_media_pipeline::processing::{ProcessResultEntry, ProcessResultStatus};

pub(super) struct ChildOutcome<'a> {
    position: usize,
    result: ProcessResultStatus,
    message: String,
    entry: Option<&'a ProcessResultEntry>,
    cancel_requested: Option<bool>,
    stamps_finish: bool,
}

impl<'a> ChildOutcome<'a> {
    pub(super) fn reported(position: usize, entry: &'a ProcessResultEntry) -> Self {
        Self {
            position,
            result: entry.status,
            message: entry.message.clone(),
            entry: Some(entry),
            cancel_requested: None,
            stamps_finish: false,
        }
    }

    pub(super) fn inline(position: usize, result: ProcessResultStatus, message: String) -> Self {
        Self {
            position,
            result,
            message,
            entry: None,
            cancel_requested: Some(false),
            stamps_finish: false,
        }
    }

    pub(super) fn aborted(position: usize, result: ProcessResultStatus, message: String) -> Self {
        Self {
            position,
            result,
            message,
            entry: None,
            cancel_requested: (result == ProcessResultStatus::Cancelled).then_some(true),
            stamps_finish: true,
        }
    }
}

pub(super) struct TerminalPlan<'a> {
    pub status: FinishedStatus,
    pub message: String,
    pub cancel_requested: bool,
    pub children: Vec<ChildOutcome<'a>>,
}

pub(super) fn apply_terminal_plan(
    snapshot: &mut OperationSnapshot,
    plan: TerminalPlan<'_>,
    now_ms: i64,
) {
    let stage = finished_stage(plan.status);
    snapshot.state = OperationState::Finished {
        status: plan.status,
        started_at_ms: snapshot.state.started_at_ms(),
        finished_at_ms: now_ms,
        cancel_requested: snapshot.state.cancel_requested() || plan.cancel_requested,
    };
    snapshot.cancellable = false;
    snapshot.progress.stage = stage;
    snapshot.progress.percentage = 100.0;
    push_operation_log(snapshot, &plan.message, Some(stage), None);
    snapshot.progress.message = plan.message;

    let mut warning_logs = Vec::new();
    for outcome in plan.children {
        let (ending, stage) = for_result(outcome.result);
        let child = &mut snapshot.children[outcome.position];
        let end = child.status.ending(
            outcome.stamps_finish.then_some(now_ms),
            outcome.cancel_requested,
        );
        let mut output_path = child.status.output_path().map(str::to_string);
        child.progress.stage = stage;
        child.progress.percentage = 100.0;
        child.progress.message = outcome.message.clone();
        child.message = Some(outcome.message);
        if let Some(entry) = outcome.entry {
            child.job_id = entry.job_id.clone();
            child.supplemental_warning = entry.supplemental_warning.clone();
            child.warnings = entry.warnings.clone();
            output_path = entry.output_path.clone();
            if let Some(warning) = &entry.supplemental_warning {
                warning_logs.push((warning.clone(), child.child_job_id.clone()));
            }
        }
        child.status = ending.status(end, output_path);
    }
    for (warning, child_job_id) in warning_logs {
        push_operation_log(snapshot, &warning, None, Some(child_job_id));
    }
}
