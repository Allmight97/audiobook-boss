use super::types::{ChildEnd, ChildJobStatus, FinishedStatus, WorkProgressStage};
use abb_media_pipeline::processing::{EventStage, ProcessResultStatus};

pub(super) const CANCELLING_STAGE: WorkProgressStage = WorkProgressStage::Cleaning;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum ChildStep {
    Running,
    Ended(Ending),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Ending {
    Completed,
    Skipped,
    Cancelled,
    Failed,
}

impl Ending {
    pub(super) fn status(self, end: ChildEnd, output_path: Option<String>) -> ChildJobStatus {
        match self {
            Self::Completed => ChildJobStatus::Completed { end, output_path },
            Self::Skipped => ChildJobStatus::Skipped(end),
            Self::Cancelled => ChildJobStatus::Cancelled(end),
            Self::Failed => ChildJobStatus::Failed(end),
        }
    }
}

pub(super) struct StageRow {
    pub result: Option<ProcessResultStatus>,
    pub event: EventStage,
    pub child: ChildStep,
    pub stage: WorkProgressStage,
}

const STAGE_TABLE: [StageRow; 7] = [
    StageRow {
        result: Some(ProcessResultStatus::Success),
        event: EventStage::Completed,
        child: ChildStep::Ended(Ending::Completed),
        stage: WorkProgressStage::Complete,
    },
    StageRow {
        result: Some(ProcessResultStatus::Skipped),
        event: EventStage::Skipped,
        child: ChildStep::Ended(Ending::Skipped),
        stage: WorkProgressStage::Complete,
    },
    StageRow {
        result: Some(ProcessResultStatus::Cancelled),
        event: EventStage::Cancelled,
        child: ChildStep::Ended(Ending::Cancelled),
        stage: WorkProgressStage::Cancelled,
    },
    StageRow {
        result: Some(ProcessResultStatus::Failed),
        event: EventStage::Failed,
        child: ChildStep::Ended(Ending::Failed),
        stage: WorkProgressStage::Failed,
    },
    StageRow {
        result: None,
        event: EventStage::Analyzing,
        child: ChildStep::Running,
        stage: WorkProgressStage::Analyzing,
    },
    StageRow {
        result: None,
        event: EventStage::Converting,
        child: ChildStep::Running,
        stage: WorkProgressStage::Converting,
    },
    StageRow {
        result: None,
        event: EventStage::Writing,
        child: ChildStep::Running,
        stage: WorkProgressStage::Writing,
    },
];

pub(super) fn for_result(status: ProcessResultStatus) -> (Ending, WorkProgressStage) {
    STAGE_TABLE
        .iter()
        .find_map(|row| match row.child {
            ChildStep::Ended(ending) if row.result == Some(status) => Some((ending, row.stage)),
            ChildStep::Ended(_) | ChildStep::Running => None,
        })
        .expect("every result status has a stage row")
}

pub(super) fn for_event(stage: EventStage) -> &'static StageRow {
    STAGE_TABLE
        .iter()
        .find(|row| row.event == stage)
        .expect("every event stage has a stage row")
}

pub(super) fn finished_stage(status: FinishedStatus) -> WorkProgressStage {
    match status {
        FinishedStatus::Completed | FinishedStatus::Mixed => WorkProgressStage::Complete,
        FinishedStatus::Cancelled => WorkProgressStage::Cancelled,
        FinishedStatus::Failed => WorkProgressStage::Failed,
    }
}
