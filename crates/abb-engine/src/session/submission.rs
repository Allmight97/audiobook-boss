use std::collections::HashMap;
use std::path::PathBuf;

use super::plans::review_cues;
use super::title::Title;
use crate::work_runtime::OperationId;
use crate::AppErrorEnvelope;
use abb_media_pipeline::audio::{AudioFile, AudioStatus};
use abb_media_pipeline::metadata::MetadataIntentPatch;
use abb_media_pipeline::output_artifact::{
    CollisionPolicy, OutputNamingConfig, OutputVerdict, PlannedOutput,
};
use abb_media_pipeline::processing::{PayloadTitle, ProcessCommandResult, ProcessPayload};

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SubmitRefusal {
    NoTitles,
    NoValidTitles,
    NoOutputDirectory,
    InvalidSource,
    AudioChoiceRequired,
    ChapterReview { message: String },
    DraftInvalid { message: String },
    NoTarget,
    SaveInProgress,
    Busy,
    MissingTitle { title_id: String, label: String },
    SourceRemoved,
    Closing,
    RestartStale,
}

impl SubmitRefusal {
    pub(crate) fn kind(&self) -> &'static str {
        match self {
            Self::NoTitles => "noTitles",
            Self::NoValidTitles => "noValidTitles",
            Self::NoOutputDirectory => "noOutputDirectory",
            Self::InvalidSource => "invalidSource",
            Self::AudioChoiceRequired => "audioChoiceRequired",
            Self::ChapterReview { .. } => "chapterReview",
            Self::DraftInvalid { .. } => "draftInvalid",
            Self::NoTarget => "noTarget",
            Self::SaveInProgress => "saveInProgress",
            Self::Busy => "busy",
            Self::MissingTitle { .. } => "missingTitle",
            Self::SourceRemoved => "sourceRemoved",
            Self::Closing => "closing",
            Self::RestartStale => "restartStale",
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct CollisionReview {
    pub review_id: u64,
    pub outputs: Vec<PlannedOutput>,
    pub choices: abb_output_artifact_core::CollisionChoices,
}

pub(crate) struct PendingReview {
    pub(crate) view: CollisionReview,
    pub(crate) draft: Draft,
}

#[derive(Debug, Clone, PartialEq)]
pub enum SubmissionStatus {
    Preparing {
        preview: bool,
    },
    Refused {
        reason: SubmitRefusal,
    },
    ReviewRequired,
    Blocked {
        message: String,
    },
    Failed {
        error: AppErrorEnvelope,
    },
    Submitted {
        operation_id: OperationId,
        title: String,
        left_out: usize,
    },
    Previewing,
    PreviewFinished {
        result: ProcessCommandResult,
    },
    Cancelled,
    FinishedBeforeRestart {
        outputs: super::exports::OutputEdits,
    },
}

#[derive(Clone)]
pub(crate) struct Draft {
    pub(crate) payload: ProcessPayload,
    pub(crate) metadata: Option<HashMap<String, MetadataIntentPatch>>,
    pub(crate) preview: bool,
    pub(crate) operation_id: OperationId,
    pub(crate) title: String,
    pub(crate) sources: Vec<PathBuf>,
    pub(crate) reviewed: Option<Vec<String>>,
    pub(crate) left_out: usize,
}

impl Draft {
    pub(crate) fn preview_id(&self) -> Option<&OperationId> {
        self.preview.then_some(&self.operation_id)
    }

    pub(crate) fn approved(mut self, policy: CollisionPolicy, signature: String) -> Self {
        self.payload.collision_policy = Some(policy);
        self.payload.preflight_signature = Some(signature);
        self
    }
}

pub(crate) struct SubmittedTitle<'a> {
    pub(crate) title: &'a Title,
    pub(crate) request: abb_media_pipeline::audio::TitleAudioRequest,
    pub(crate) has_title: bool,
}

pub(crate) struct DraftInputs {
    pub(crate) output_directory: Option<String>,
    pub(crate) naming: OutputNamingConfig,
    pub(crate) preview: bool,
}

pub(crate) fn build_draft(
    titles: &[SubmittedTitle<'_>],
    inputs: DraftInputs,
    pending: impl Fn(&[String]) -> HashMap<String, MetadataIntentPatch>,
    label: impl Fn(&AudioFile) -> String,
) -> Result<Draft, SubmitRefusal> {
    if titles.is_empty() {
        return Err(SubmitRefusal::NoTitles);
    }
    if titles.iter().any(|submitted| {
        submitted.title.is_grouped()
            && submitted
                .title
                .files()
                .any(|source| matches!(source.status, AudioStatus::Failed { .. }))
    }) {
        return Err(SubmitRefusal::InvalidSource);
    }
    let valid: Vec<&SubmittedTitle<'_>> = titles
        .iter()
        .filter(|submitted| submitted.title.is_submittable())
        .collect();
    if valid.is_empty() {
        return Err(SubmitRefusal::NoValidTitles);
    }
    if valid
        .iter()
        .any(|submitted| submitted.title.choice_required())
    {
        return Err(SubmitRefusal::AudioChoiceRequired);
    }
    let export_needs_title = !inputs.preview;
    let untitled = export_needs_title
        .then(|| valid.iter().find(|title| !title.has_title))
        .flatten();
    if let Some(untitled) = untitled {
        return Err(SubmitRefusal::MissingTitle {
            title_id: untitled.title.id().to_string(),
            label: label(untitled.title.anchor()),
        });
    }
    let Some(output_dir) = inputs.output_directory else {
        return Err(SubmitRefusal::NoOutputDirectory);
    };

    for submitted in &valid {
        review_cues(&submitted.title.source_files())
            .map_err(|message| SubmitRefusal::ChapterReview { message })?;
    }
    let payload_titles: Vec<PayloadTitle> = valid
        .iter()
        .map(|submitted| submitted.title.payload(submitted.request.clone()))
        .collect();
    let anchors: Vec<String> = payload_titles
        .iter()
        .map(|title| title.anchor.clone())
        .collect();
    let metadata = pending(&anchors);
    let first = label_with_edit(valid[0].title.anchor(), &metadata, &label);
    let title = match valid.len() {
        1 => first,
        count => format!("{first} + {} more", count - 1),
    };
    let sources = valid
        .iter()
        .flat_map(|submitted| submitted.title.source_paths().cloned())
        .collect();
    Ok(Draft {
        payload: ProcessPayload {
            titles: payload_titles,
            output_dir,
            naming: inputs.naming,
            collision_policy: None,
            preflight_signature: None,
            aac_decoder: None,
        },
        metadata: (!metadata.is_empty()).then_some(metadata),
        operation_id: OperationId::new(),
        preview: inputs.preview,
        title,
        sources,
        reviewed: None,
        left_out: titles.len() - valid.len(),
    })
}

fn label_with_edit(
    anchor: &AudioFile,
    metadata: &HashMap<String, MetadataIntentPatch>,
    label: impl Fn(&AudioFile) -> String,
) -> String {
    let edited = metadata
        .get(anchor.path.to_string_lossy().as_ref())
        .and_then(|patch| match &patch.title {
            Some(abb_media_pipeline::metadata::PatchOp::Set(title)) if !title.trim().is_empty() => {
                Some(title.trim().to_string())
            }
            _ => None,
        });
    edited.unwrap_or_else(|| label(anchor))
}

pub(crate) fn title_label(file: &AudioFile) -> String {
    file.label.clone()
}

pub(crate) fn collisions(outputs: &[PlannedOutput]) -> Vec<String> {
    let mut collisions: Vec<String> = outputs
        .iter()
        .filter_map(|output| {
            let collision = output.collision.as_ref()?;
            Some(format!(
                "{}|{:?}|{}",
                output.requested_path,
                collision.kind,
                collision.conflicting_path.as_deref().unwrap_or_default()
            ))
        })
        .collect();
    collisions.sort();
    collisions
}

pub(crate) enum PlanVerdict {
    Proceed,
    Review(Vec<PlannedOutput>),
    Blocked(String),
}

pub(crate) fn plan_verdict(
    plan: &abb_media_pipeline::processing::ProcessingPreflightPlan,
) -> PlanVerdict {
    if let Some(message) = plan
        .outputs
        .iter()
        .find(|output| output.verdict() == OutputVerdict::Blocked)
        .and_then(|output| output.review.as_ref())
        .map(|review| review.message.clone())
    {
        return PlanVerdict::Blocked(message);
    }
    if plan
        .outputs
        .iter()
        .all(|output| output.verdict() == OutputVerdict::Proceed)
    {
        PlanVerdict::Proceed
    } else {
        PlanVerdict::Review(
            plan.outputs
                .iter()
                .filter(|output| output.collision.is_some())
                .cloned()
                .collect(),
        )
    }
}

#[cfg(test)]
#[path = "submission_tests.rs"]
mod tests;
