mod panel;
mod status_section;
pub mod timing;
mod work_section;

pub use panel::StatusAndWorkPanel;

use abb_engine::work_runtime::WorkProgressStage;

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

#[cfg(test)]
#[path = "status_tests.rs"]
mod tests;
