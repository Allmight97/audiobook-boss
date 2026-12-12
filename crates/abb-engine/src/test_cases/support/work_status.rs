use crate::work_runtime::{
    ActiveStatus, ChildJobSnapshot, ChildJobStatus, FinishedStatus, OperationSnapshot,
    OperationState, TitleCancel,
};

pub(crate) fn active(operation: &OperationSnapshot) -> Option<ActiveStatus> {
    match operation.state {
        OperationState::Active { status, .. } => Some(status),
        OperationState::Accepted | OperationState::Finished { .. } => None,
    }
}

pub(crate) fn finished(operation: &OperationSnapshot) -> Option<FinishedStatus> {
    match operation.state {
        OperationState::Finished { status, .. } => Some(status),
        OperationState::Accepted | OperationState::Active { .. } => None,
    }
}

pub(crate) fn finished_at(operation: &OperationSnapshot) -> Option<i64> {
    match operation.state {
        OperationState::Finished { finished_at_ms, .. } => Some(finished_at_ms),
        OperationState::Accepted | OperationState::Active { .. } => None,
    }
}

pub(crate) fn kind(child: &ChildJobSnapshot) -> &'static str {
    match child.status {
        ChildJobStatus::Queued { .. } => "queued",
        ChildJobStatus::Running { .. } => "running",
        ChildJobStatus::Completed { .. } => "completed",
        ChildJobStatus::Skipped(_) => "skipped",
        ChildJobStatus::Cancelled(_) => "cancelled",
        ChildJobStatus::Failed(_) => "failed",
    }
}

pub(crate) fn title_cancel(child: &ChildJobSnapshot) -> Option<TitleCancel> {
    match child.status {
        ChildJobStatus::Queued { cancel, .. } | ChildJobStatus::Running { cancel, .. } => {
            Some(cancel)
        }
        ChildJobStatus::Completed { .. }
        | ChildJobStatus::Skipped(_)
        | ChildJobStatus::Cancelled(_)
        | ChildJobStatus::Failed(_) => None,
    }
}

pub(crate) fn finished_at_of(child: &ChildJobSnapshot) -> Option<i64> {
    child.status.end().and_then(|end| end.finished_at_ms)
}
