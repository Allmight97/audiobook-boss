use abb_engine::work_runtime::{
    ActiveStatus, ChildJobSnapshot, ChildJobStatus, FinishedStatus, OperationSnapshot,
    OperationState,
};

use super::stage_label;

pub fn format_eta_remaining(eta_seconds: f64) -> String {
    let total = if eta_seconds.is_finite() {
        eta_seconds.max(0.0).round() as u64
    } else {
        0
    };
    let hours = total / 3600;
    let minutes = (total % 3600) / 60;
    let seconds = total % 60;
    if hours > 0 {
        format!("{hours}:{minutes:02}:{seconds:02} left")
    } else {
        format!("{minutes:02}:{seconds:02} left")
    }
}

pub fn format_elapsed(started_at_ms: Option<i64>, finished_at_ms: Option<i64>) -> Option<String> {
    let (started, finished) = (started_at_ms?, finished_at_ms?);
    let total = ((finished - started).max(0) as f64 / 1000.0).round() as i64;
    Some(format!("{:02}:{:02}", total / 60, total % 60))
}

fn with_elapsed(label: &str, started: Option<i64>, finished: Option<i64>) -> String {
    match format_elapsed(started, finished) {
        Some(elapsed) => format!("{label} in {elapsed}"),
        None => label.to_string(),
    }
}

pub fn operation_running(op: &OperationSnapshot) -> bool {
    matches!(
        op.state,
        OperationState::Active {
            status: ActiveStatus::Running,
            ..
        }
    )
}

pub fn operation_eta(op: &OperationSnapshot) -> Option<String> {
    op.progress
        .eta_seconds
        .filter(|_| operation_running(op))
        .map(format_eta_remaining)
}

pub fn operation_status_text(op: &OperationSnapshot) -> String {
    match op.state {
        OperationState::Accepted => "Waiting".into(),
        OperationState::Active {
            status: ActiveStatus::Running,
            ..
        } => stage_label(op.progress.stage).into(),
        OperationState::Active {
            status: ActiveStatus::Cancelling,
            ..
        } => "Cancelling".into(),
        OperationState::Finished {
            status,
            started_at_ms,
            finished_at_ms,
            ..
        } => match status {
            FinishedStatus::Completed => {
                with_elapsed("Complete", started_at_ms, Some(finished_at_ms))
            }
            FinishedStatus::Cancelled => "Cancelled".into(),
            FinishedStatus::Failed => "Failed".into(),
            FinishedStatus::Mixed => with_elapsed("Finished", started_at_ms, Some(finished_at_ms)),
        },
    }
}

pub fn operation_progress_text(op: &OperationSnapshot) -> String {
    let percent = format!("{:.0}%", op.progress.percentage);
    match operation_eta(op) {
        Some(eta) => format!("{percent} · {eta}"),
        None => percent,
    }
}

pub fn child_status_label(status: &ChildJobStatus) -> &'static str {
    match status {
        ChildJobStatus::Queued { .. } => "Queued",
        ChildJobStatus::Running { .. } => "Running",
        ChildJobStatus::Completed { .. } => "Complete",
        ChildJobStatus::Skipped(_) => "Skipped",
        ChildJobStatus::Cancelled(_) => "Cancelled",
        ChildJobStatus::Failed(_) => "Failed",
    }
}

pub fn child_status_text(child: &ChildJobSnapshot) -> String {
    let label = child_status_label(&child.status);
    match &child.status {
        ChildJobStatus::Queued { .. } | ChildJobStatus::Running { .. }
            if child.status.cancel_requested() =>
        {
            "Cancelling".into()
        }
        ChildJobStatus::Running { .. } => {
            let running = format!("{label} ({:.1}%)", child.progress.percentage);
            match child.progress.eta_seconds {
                Some(eta) => format!("{running} · {}", format_eta_remaining(eta)),
                None => running,
            }
        }
        ChildJobStatus::Completed { end, .. } => {
            with_elapsed(label, end.started_at_ms, end.finished_at_ms)
        }
        ChildJobStatus::Queued { .. }
        | ChildJobStatus::Skipped(_)
        | ChildJobStatus::Cancelled(_)
        | ChildJobStatus::Failed(_) => label.into(),
    }
}
