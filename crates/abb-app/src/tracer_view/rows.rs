use abb_engine::session::{InputNotice, SubmissionStatus, SubmitRefusal, TitlesSnapshot};
use abb_engine::work_runtime::{OperationId, WorkOperationsSnapshot, WorkProgressStage};

#[derive(Debug, Clone, PartialEq)]
pub struct TitleRow {
    pub name: String,
    pub files: usize,
    pub status: &'static str,
    pub duration: String,
}

#[derive(Debug, Clone, PartialEq)]
pub struct WorkRow {
    pub operation_id: OperationId,
    pub title: String,
    pub message: String,
    pub fraction: f32,
    pub cancellable: bool,
}

pub fn format_duration(seconds: f64) -> String {
    if !seconds.is_finite() || seconds <= 0.0 {
        return "---".to_string();
    }
    let whole = seconds.floor() as u64;
    let (hours, minutes, secs) = (whole / 3600, (whole % 3600) / 60, whole % 60);
    if hours > 0 {
        format!("{hours}:{minutes:02}:{secs:02}")
    } else {
        format!("{minutes}:{secs:02}")
    }
}

pub fn title_rows(titles: &TitlesSnapshot) -> Vec<TitleRow> {
    titles
        .titles
        .iter()
        .map(|title| TitleRow {
            name: title.anchor.label.clone(),
            files: title.sources.len(),
            status: if title.anchor.probed().is_some() {
                "Ready"
            } else {
                "Not readable"
            },
            duration: format_duration(title.totals.duration_seconds),
        })
        .collect()
}

pub fn notice_text(notice: &InputNotice) -> String {
    match notice {
        InputNotice::OrderLocked => {
            "Order locked while processing. Wait for completion to add files.".to_string()
        }
        InputNotice::NoSupportedFiles { formats_text } => {
            format!("No supported audio files found. Please use {formats_text} files.")
        }
        InputNotice::DuplicatesOnly => {
            "No new files added. All analyzed files were already in the list.".to_string()
        }
        InputNotice::SkippedPaths { skipped } => {
            std::iter::once("Skipped what ABB could not read:".to_string())
                .chain(
                    skipped
                        .iter()
                        .map(|path| format!("{} ({})", path.path, path.reason)),
                )
                .collect::<Vec<_>>()
                .join("\n")
        }
        InputNotice::AnalysisFailed { error } => error.message.clone(),
    }
}

fn stage_label(stage: WorkProgressStage) -> &'static str {
    match stage {
        WorkProgressStage::Pending => "Waiting",
        WorkProgressStage::Analyzing => "Analyzing",
        WorkProgressStage::Converting => "Converting",
        WorkProgressStage::Writing => "Writing",
        WorkProgressStage::Cleaning => "Cleaning up",
        WorkProgressStage::Complete => "Complete",
        WorkProgressStage::Failed => "Failed",
        WorkProgressStage::Cancelled => "Cancelled",
    }
}

pub fn refusal_text(reason: &SubmitRefusal) -> String {
    match reason {
        SubmitRefusal::NoTitles => "Import at least one audio file before encoding.".to_string(),
        SubmitRefusal::NoValidTitles => "No readable audio files are ready to encode.".to_string(),
        SubmitRefusal::NoOutputDirectory => "Choose an output folder before encoding.".to_string(),
        SubmitRefusal::InvalidSource => "One or more source files are not readable.".to_string(),
        SubmitRefusal::AudioChoiceRequired => {
            "Choose an audio format for grouped titles before encoding.".to_string()
        }
        SubmitRefusal::ChapterReview { message } | SubmitRefusal::DraftInvalid { message } => {
            message.clone()
        }
        SubmitRefusal::NoTarget => "No export target is selected.".to_string(),
        SubmitRefusal::SaveInProgress => {
            "Wait for metadata Save to finish before encoding.".to_string()
        }
        SubmitRefusal::Busy => "An export is already preparing.".to_string(),
        SubmitRefusal::MissingTitle { label, .. } => {
            format!("'{label}' is no longer in the list.")
        }
        SubmitRefusal::SourceRemoved => "A source file was removed before encoding.".to_string(),
        SubmitRefusal::Closing => "ABB is shutting down.".to_string(),
        SubmitRefusal::RestartStale => "This restart offer is no longer current.".to_string(),
    }
}

pub fn submission_text(status: &SubmissionStatus) -> String {
    match status {
        SubmissionStatus::Preparing { preview: true } => "Preparing preview...".to_string(),
        SubmissionStatus::Preparing { preview: false } => "Preparing export...".to_string(),
        SubmissionStatus::Refused { reason } => refusal_text(reason),
        SubmissionStatus::ReviewRequired => {
            "Existing output files need a decision before encoding.".to_string()
        }
        SubmissionStatus::Blocked { message } => message.clone(),
        SubmissionStatus::Failed { error } => error.message.clone(),
        SubmissionStatus::Submitted {
            title, left_out, ..
        } if *left_out > 0 => format!("Started {title} ({left_out} left out)."),
        SubmissionStatus::Submitted { title, .. } => format!("Started {title}."),
        SubmissionStatus::Previewing => "Rendering preview...".to_string(),
        SubmissionStatus::PreviewFinished { .. } => "Preview finished.".to_string(),
        SubmissionStatus::Cancelled => "Export cancelled.".to_string(),
        SubmissionStatus::FinishedBeforeRestart { .. } => {
            "This title finished before restarting.".to_string()
        }
    }
}

pub fn work_rows(work: &WorkOperationsSnapshot) -> Vec<WorkRow> {
    work.order
        .iter()
        .filter_map(|id| work.operations.iter().find(|op| &op.operation_id == id))
        .map(|op| WorkRow {
            operation_id: op.operation_id.clone(),
            title: op.title.clone(),
            message: if op.progress.message.is_empty() {
                stage_label(op.progress.stage).to_string()
            } else {
                op.progress.message.clone()
            },
            fraction: (op.progress.percentage / 100.0).clamp(0.0, 1.0),
            cancellable: op.cancellable && !op.state.is_finished(),
        })
        .collect()
}
