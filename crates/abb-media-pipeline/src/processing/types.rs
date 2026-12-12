use crate::audio;
use crate::errors::AppErrorEnvelope;
use crate::output_artifact::{
    CollisionPolicy, OutputNamingConfig, PlannedOutput, SupplementalProcessingAsset,
};
use abb_output_artifact_core::CollisionChoices;

#[derive(Debug, Clone)]
pub struct TitleSource {
    pub path: String,
    pub input_id: String,
    pub chapter_plan: Option<crate::metadata::ChapterPlan>,
    pub companions: Vec<SupplementalProcessingAsset>,
}

#[derive(Debug, Clone)]
pub struct PayloadTitle {
    pub input_id: String,
    pub anchor: String,
    pub sources: Vec<TitleSource>,
    pub audio_request: audio::TitleAudioRequest,
}

impl PayloadTitle {
    pub(crate) fn companions(&self) -> Vec<SupplementalProcessingAsset> {
        let mut seen_paths = std::collections::HashSet::new();
        self.sources
            .iter()
            .flat_map(|source| &source.companions)
            .filter(|asset| seen_paths.insert(asset.path.clone()))
            .cloned()
            .collect()
    }
}

#[derive(Clone)]
pub struct ProcessPayload {
    pub titles: Vec<PayloadTitle>,
    pub output_dir: String,
    pub naming: OutputNamingConfig,
    pub collision_policy: Option<CollisionPolicy>,
    pub preflight_signature: Option<String>,
    pub aac_decoder: Option<audio::AacDecoder>,
}

impl ProcessPayload {
    pub(crate) fn accepted_aac_decoder(&self) -> crate::errors::Result<audio::AacDecoder> {
        self.aac_decoder.ok_or_else(|| {
            crate::errors::MediaError::InvalidInput(
                "This export did not record its AAC decoder when it was accepted.".into(),
            )
        })
    }
}

#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize, specta::Type)]
#[serde(rename_all = "camelCase")]
pub struct ProcessingPreflightPlan {
    pub preview: bool,
    pub collision_policy: CollisionPolicy,
    pub plan_signature: String,
    pub outputs: Vec<PlannedOutput>,
    pub choices: CollisionChoices,
    pub audio_plans: Vec<audio::TitleAudioPlan>,
}

#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize, specta::Type)]
#[serde(rename_all = "camelCase")]
pub struct ProcessResultEntry {
    #[specta(type = specta_typescript::Number)]
    pub input_index: usize,
    pub status: ProcessResultStatus,
    pub message: String,
    pub error: Option<AppErrorEnvelope>,
    pub output_path: Option<String>,
    pub job_id: Option<String>,
    pub supplemental_warning: Option<String>,
    pub warnings: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize, specta::Type)]
#[serde(rename_all = "camelCase")]
pub struct ProcessCommandResult {
    pub summary: OperationResultSummary,
    pub terminal_class: RunTerminalClass,
    pub results: Vec<ProcessResultEntry>,
}

impl ProcessCommandResult {
    pub fn new(results: Vec<ProcessResultEntry>) -> Self {
        let summary = summarize_result_statuses(results.iter().map(|result| result.status));
        let terminal_class = classify_run_terminal(&summary);

        Self {
            summary,
            terminal_class,
            results,
        }
    }
}

#[derive(
    Debug, Default, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize, specta::Type,
)]
#[serde(rename_all = "camelCase")]
pub enum OperationKind {
    #[default]
    ProcessingBatch,
    MetadataSave,
}

impl OperationKind {
    pub fn log_label(self) -> &'static str {
        match self {
            OperationKind::ProcessingBatch => "processing_batch",
            OperationKind::MetadataSave => "metadata_save",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize, specta::Type)]
#[serde(rename_all = "camelCase")]
pub struct OperationResultSummary {
    #[specta(type = specta_typescript::Number)]
    pub total: usize,
    #[specta(type = specta_typescript::Number)]
    pub succeeded: usize,
    #[specta(type = specta_typescript::Number)]
    pub skipped: usize,
    #[specta(type = specta_typescript::Number)]
    pub cancelled: usize,
    #[specta(type = specta_typescript::Number)]
    pub failed: usize,
}

#[derive(Debug, Clone, Copy, serde::Serialize, serde::Deserialize, PartialEq, Eq, specta::Type)]
#[serde(rename_all = "camelCase")]
pub enum ProcessResultStatus {
    Success,
    Skipped,
    Cancelled,
    Failed,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize, specta::Type)]
#[serde(rename_all = "camelCase")]
pub enum RunTerminalClass {
    Empty,
    Success,
    Skipped,
    Cancelled,
    Failed,
    Mixed,
}

pub fn summarize_result_statuses(
    statuses: impl IntoIterator<Item = ProcessResultStatus>,
) -> OperationResultSummary {
    let mut summary = OperationResultSummary {
        total: 0,
        succeeded: 0,
        skipped: 0,
        cancelled: 0,
        failed: 0,
    };

    for status in statuses {
        summary.total += 1;
        match status {
            ProcessResultStatus::Success => summary.succeeded += 1,
            ProcessResultStatus::Skipped => summary.skipped += 1,
            ProcessResultStatus::Cancelled => summary.cancelled += 1,
            ProcessResultStatus::Failed => summary.failed += 1,
        }
    }

    summary
}

pub fn classify_run_terminal(summary: &OperationResultSummary) -> RunTerminalClass {
    let mut classes = [
        (summary.succeeded, RunTerminalClass::Success),
        (summary.skipped, RunTerminalClass::Skipped),
        (summary.cancelled, RunTerminalClass::Cancelled),
        (summary.failed, RunTerminalClass::Failed),
    ]
    .into_iter()
    .filter_map(|(count, class)| (count > 0).then_some(class));
    let Some(first) = classes.next() else {
        return RunTerminalClass::Empty;
    };
    if classes.next().is_some() {
        RunTerminalClass::Mixed
    } else {
        first
    }
}

#[cfg(test)]
#[path = "types_tests.rs"]
mod tests;
