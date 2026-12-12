use abb_engine::session::{InputNotice, TitlesSnapshot};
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
