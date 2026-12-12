use abb_media_pipeline::processing::{OperationKind, ProcessPayload};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;

#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize, specta::Type)]
#[serde(transparent)]
pub struct OperationId(pub String);

impl OperationId {
    pub fn new() -> Self {
        Self(uuid::Uuid::new_v4().to_string())
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl Default for OperationId {
    fn default() -> Self {
        Self::new()
    }
}

impl std::fmt::Display for OperationId {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}", self.0)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, specta::Type)]
#[serde(tag = "phase", rename_all = "camelCase")]
pub enum OperationState {
    Accepted,
    #[serde(rename_all = "camelCase")]
    Active {
        status: ActiveStatus,
        #[specta(type = Option<specta_typescript::Number>)]
        started_at_ms: Option<i64>,
    },
    #[serde(rename_all = "camelCase")]
    Finished {
        status: FinishedStatus,
        #[specta(type = Option<specta_typescript::Number>)]
        started_at_ms: Option<i64>,
        #[specta(type = specta_typescript::Number)]
        finished_at_ms: i64,
        cancel_requested: bool,
    },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, specta::Type)]
#[serde(rename_all = "camelCase")]
pub enum ActiveStatus {
    Running,
    Cancelling,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, specta::Type)]
#[serde(rename_all = "camelCase")]
pub enum FinishedStatus {
    Completed,
    Cancelled,
    Failed,
    Mixed,
}

impl OperationState {
    pub fn is_finished(&self) -> bool {
        matches!(self, Self::Finished { .. })
    }

    pub fn cancel_requested(&self) -> bool {
        match self {
            Self::Accepted
            | Self::Active {
                status: ActiveStatus::Running,
                ..
            } => false,
            Self::Active {
                status: ActiveStatus::Cancelling,
                ..
            } => true,
            Self::Finished {
                cancel_requested, ..
            } => *cancel_requested,
        }
    }

    pub fn started_at_ms(&self) -> Option<i64> {
        match self {
            Self::Accepted => None,
            Self::Active { started_at_ms, .. } | Self::Finished { started_at_ms, .. } => {
                *started_at_ms
            }
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, specta::Type)]
#[serde(rename_all = "camelCase")]
pub enum TitleCancel {
    Unavailable,
    Offered,
    Requested,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, specta::Type)]
#[serde(rename_all = "camelCase")]
pub struct ChildEnd {
    #[specta(type = Option<specta_typescript::Number>)]
    pub started_at_ms: Option<i64>,
    #[specta(type = Option<specta_typescript::Number>)]
    pub finished_at_ms: Option<i64>,
    pub cancel_requested: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, specta::Type)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum ChildJobStatus {
    Queued {
        position: u32,
        of: u32,
        cancel: TitleCancel,
    },
    #[serde(rename_all = "camelCase")]
    Running {
        #[specta(type = specta_typescript::Number)]
        started_at_ms: i64,
        cancel: TitleCancel,
    },
    #[serde(rename_all = "camelCase")]
    Completed {
        #[serde(flatten)]
        end: ChildEnd,
        output_path: Option<String>,
    },
    Skipped(ChildEnd),
    Cancelled(ChildEnd),
    Failed(ChildEnd),
}

impl ChildJobStatus {
    pub fn end(&self) -> Option<&ChildEnd> {
        match self {
            Self::Queued { .. } | Self::Running { .. } => None,
            Self::Completed { end, .. }
            | Self::Skipped(end)
            | Self::Cancelled(end)
            | Self::Failed(end) => Some(end),
        }
    }

    pub fn cancel_requested(&self) -> bool {
        match self {
            Self::Queued { cancel, .. } | Self::Running { cancel, .. } => {
                *cancel == TitleCancel::Requested
            }
            Self::Completed { end, .. }
            | Self::Skipped(end)
            | Self::Cancelled(end)
            | Self::Failed(end) => end.cancel_requested,
        }
    }

    pub fn output_path(&self) -> Option<&str> {
        match self {
            Self::Completed { output_path, .. } => output_path.as_deref(),
            Self::Queued { .. }
            | Self::Running { .. }
            | Self::Skipped(_)
            | Self::Cancelled(_)
            | Self::Failed(_) => None,
        }
    }

    pub(super) fn ending(
        &self,
        finished_now: Option<i64>,
        cancel_requested: Option<bool>,
    ) -> ChildEnd {
        ChildEnd {
            started_at_ms: self.started_at_ms(),
            finished_at_ms: self
                .end()
                .and_then(|end| end.finished_at_ms)
                .or(finished_now),
            cancel_requested: cancel_requested.unwrap_or_else(|| self.cancel_requested()),
        }
    }

    pub fn started_at_ms(&self) -> Option<i64> {
        match self {
            Self::Queued { .. } => None,
            Self::Running { started_at_ms, .. } => Some(*started_at_ms),
            Self::Completed { end, .. }
            | Self::Skipped(end)
            | Self::Cancelled(end)
            | Self::Failed(end) => end.started_at_ms,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, specta::Type)]
#[serde(rename_all = "camelCase")]
pub enum WorkProgressStage {
    Pending,
    Analyzing,
    Converting,
    Writing,
    Cleaning,
    Complete,
    Failed,
    Cancelled,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, specta::Type)]
#[serde(rename_all = "camelCase")]
pub struct ProgressSnapshot {
    pub stage: WorkProgressStage,
    #[specta(type = specta_typescript::Number)]
    pub percentage: f32,
    pub message: String,
    pub eta_seconds: Option<f64>,
}

impl ProgressSnapshot {
    pub fn pending(message: impl Into<String>) -> Self {
        Self {
            stage: WorkProgressStage::Pending,
            percentage: 0.0,
            message: message.into(),
            eta_seconds: None,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, specta::Type)]
#[serde(rename_all = "camelCase")]
pub struct ChildJobSnapshot {
    pub child_job_id: String,
    pub operation_id: OperationId,
    pub label: String,
    pub status: ChildJobStatus,
    pub progress: ProgressSnapshot,
    pub source_path: Option<String>,
    #[specta(type = Option<specta_typescript::Number>)]
    pub input_index: Option<usize>,
    pub input_id: Option<String>,
    #[serde(skip)]
    pub source_input_ids: Vec<String>,
    pub job_id: Option<String>,
    pub message: Option<String>,
    pub supplemental_warning: Option<String>,
    pub warnings: Vec<String>,
    pub output_update: Option<abb_media_pipeline::processing::OutputUpdate>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, specta::Type)]
#[serde(rename_all = "camelCase")]
pub struct OperationLogEntry {
    pub message: String,
    pub stage: Option<WorkProgressStage>,
    pub child_job_id: Option<String>,
}

pub const OPERATION_LOG_TAIL_CAP: usize = 20;

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize, specta::Type)]
#[serde(rename_all = "camelCase")]
pub struct ChildCounts {
    pub queued: u32,
    pub running: u32,
    pub completed: u32,
    pub skipped: u32,
    pub cancelled: u32,
    pub failed: u32,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, specta::Type)]
#[serde(rename_all = "camelCase")]
pub struct OperationSnapshot {
    pub operation_id: OperationId,
    #[specta(type = specta_typescript::Number)]
    pub sequence: u64,
    #[specta(type = specta_typescript::Number)]
    pub revision: u64,
    pub kind: OperationKind,
    #[serde(flatten)]
    pub state: OperationState,
    pub title: String,
    pub cancellable: bool,
    pub progress: ProgressSnapshot,
    pub children: Vec<ChildJobSnapshot>,
    pub counts: ChildCounts,
    pub log_tail: Vec<OperationLogEntry>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, specta::Type)]
#[serde(rename_all = "camelCase")]
pub struct WorkOperationsSnapshot {
    #[specta(type = specta_typescript::Number)]
    pub revision: u64,
    pub order: Vec<OperationId>,
    pub operations: Vec<OperationSnapshot>,
    pub concurrency_locked: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, specta::Type)]
#[serde(rename_all = "camelCase")]
pub struct WorkOperationsUpdate {
    #[specta(type = specta_typescript::Number)]
    pub revision: u64,
    pub order: Vec<OperationId>,
    pub changed: Option<OperationSnapshot>,
    pub concurrency_locked: bool,
}

#[derive(Debug, Clone)]
pub struct WorkSubmissionAccepted {
    pub operation_id: OperationId,
    pub snapshot: OperationSnapshot,
    pub(crate) titles: Vec<std::sync::Arc<abb_media_pipeline::processing::TitleOutput>>,
}

#[derive(Clone)]
pub struct SubmitProcessingOperationRequest {
    pub operation_id: OperationId,
    pub payload: ProcessPayload,
    pub metadata: Option<HashMap<String, abb_media_pipeline::metadata::MetadataIntentPatch>>,
    pub title: String,
}
