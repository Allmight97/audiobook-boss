mod panel;
mod status_section;
pub mod timing;
mod work_section;

pub use panel::StatusAndWorkPanel;

use abb_engine::work_runtime::{OperationSnapshot, WorkProgressStage};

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

pub(super) fn operation_message(op: &OperationSnapshot) -> String {
    if op.progress.message.is_empty() {
        stage_label(op.progress.stage).to_string()
    } else {
        op.progress.message.clone()
    }
}

#[cfg(test)]
#[path = "status_tests.rs"]
pub(super) mod tests;
