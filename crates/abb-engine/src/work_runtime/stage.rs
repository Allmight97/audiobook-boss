use super::types::{ChildEnd, ChildJobStatus, FinishedStatus, WorkProgressStage};
use abb_media_pipeline::processing::{EventStage, ProcessResultStatus};

pub(super) const CANCELLING_STAGE: WorkProgressStage = WorkProgressStage::Cleaning;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum ChildStep {
    Running(WorkProgressStage),
    Ended(ProcessResultStatus),
}

impl From<EventStage> for ChildStep {
    fn from(event: EventStage) -> Self {
        match event {
            EventStage::Analyzing => Self::Running(WorkProgressStage::Analyzing),
            EventStage::Converting => Self::Running(WorkProgressStage::Converting),
            EventStage::Writing => Self::Running(WorkProgressStage::Writing),
            EventStage::Completed => Self::Ended(ProcessResultStatus::Success),
            EventStage::Skipped => Self::Ended(ProcessResultStatus::Skipped),
            EventStage::Failed => Self::Ended(ProcessResultStatus::Failed),
            EventStage::Cancelled => Self::Ended(ProcessResultStatus::Cancelled),
        }
    }
}

impl ChildStep {
    pub(super) fn stage(self) -> WorkProgressStage {
        match self {
            Self::Running(stage) => stage,
            Self::Ended(result) => ended_stage(result),
        }
    }
}

pub(super) fn ended_stage(result: ProcessResultStatus) -> WorkProgressStage {
    match result {
        ProcessResultStatus::Success | ProcessResultStatus::Skipped => WorkProgressStage::Complete,
        ProcessResultStatus::Cancelled => WorkProgressStage::Cancelled,
        ProcessResultStatus::Failed => WorkProgressStage::Failed,
    }
}

pub(super) fn ended_status(
    result: ProcessResultStatus,
    end: ChildEnd,
    output_path: Option<String>,
) -> ChildJobStatus {
    match result {
        ProcessResultStatus::Success => ChildJobStatus::Completed { end, output_path },
        ProcessResultStatus::Skipped => ChildJobStatus::Skipped(end),
        ProcessResultStatus::Cancelled => ChildJobStatus::Cancelled(end),
        ProcessResultStatus::Failed => ChildJobStatus::Failed(end),
    }
}

pub(super) fn finished_stage(status: FinishedStatus) -> WorkProgressStage {
    match status {
        FinishedStatus::Completed | FinishedStatus::Mixed => WorkProgressStage::Complete,
        FinishedStatus::Cancelled => WorkProgressStage::Cancelled,
        FinishedStatus::Failed => WorkProgressStage::Failed,
    }
}
