mod panel;
mod status_section;
mod work_section;

pub use panel::StatusAndWorkPanel;

use abb_engine::work_runtime::{OperationId, WorkOperationsSnapshot, WorkProgressStage};

#[derive(Debug, Clone, PartialEq)]
pub struct WorkRow {
    pub operation_id: OperationId,
    pub title: String,
    pub message: String,
    pub fraction: f32,
    pub cancellable: bool,
}

pub(super) fn stage_label(stage: WorkProgressStage) -> &'static str {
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
                stage_label(op.progress.stage).into()
            } else {
                op.progress.message.clone()
            },
            fraction: (op.progress.percentage / 100.0).clamp(0.0, 1.0),
            cancellable: op.cancellable && !op.state.is_finished(),
        })
        .collect()
}

#[cfg(test)]
#[path = "status_tests.rs"]
mod tests;
