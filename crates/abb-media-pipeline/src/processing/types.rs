use super::OperationResultSummary;
use crate::audio;
use crate::errors::AppErrorEnvelope;
use crate::output_artifact::{
    CollisionPolicy, OutputNamingConfig, PlannedOutput, SupplementalProcessingAsset,
};
use abb_output_artifact_core::CollisionChoices;
pub use abb_processing_core::ProcessResultStatus;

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
    pub terminal_class: abb_processing_core::RunTerminalClass,
    pub results: Vec<ProcessResultEntry>,
}

impl ProcessCommandResult {
    pub fn new(results: Vec<ProcessResultEntry>) -> Self {
        let summary = abb_processing_core::summarize_result_statuses(
            results.iter().map(|result| result.status),
        );
        let terminal_class = abb_processing_core::classify_run_terminal(&summary);

        Self {
            summary,
            terminal_class,
            results,
        }
    }
}
