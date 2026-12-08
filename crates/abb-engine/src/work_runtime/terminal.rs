use super::types::FinishedStatus;
use abb_media_pipeline::processing::{
    classify_run_terminal, OperationResultSummary, RunTerminalClass,
};

pub(crate) fn work_status_from_summary(summary: &OperationResultSummary) -> FinishedStatus {
    match classify_run_terminal(summary) {
        RunTerminalClass::Empty | RunTerminalClass::Success | RunTerminalClass::Skipped => {
            FinishedStatus::Completed
        }
        RunTerminalClass::Cancelled => FinishedStatus::Cancelled,
        RunTerminalClass::Failed => FinishedStatus::Failed,
        RunTerminalClass::Mixed => FinishedStatus::Mixed,
    }
}

pub(crate) fn terminal_message(summary: &OperationResultSummary) -> String {
    if summary.failed > 0 {
        return format!(
            "Finished with {} succeeded, {} failed, {} skipped, {} cancelled.",
            summary.succeeded, summary.failed, summary.skipped, summary.cancelled
        );
    }
    if summary.cancelled > 0 {
        if summary.skipped > 0 {
            if summary.succeeded == 0 {
                return format!(
                    "Finished with {} skipped and {} cancelled.",
                    summary.skipped, summary.cancelled
                );
            }
            return format!(
                "Finished with {} succeeded, {} skipped, {} cancelled.",
                summary.succeeded, summary.skipped, summary.cancelled
            );
        }
        return format!(
            "Finished with {} succeeded and {} cancelled.",
            summary.succeeded, summary.cancelled
        );
    }
    if summary.skipped > 0 && summary.succeeded > 0 {
        return format!(
            "Finished with {} succeeded and {} skipped.",
            summary.succeeded, summary.skipped
        );
    }
    if summary.skipped > 0 && summary.succeeded == 0 {
        return format!("Skipped {} item(s).", summary.skipped);
    }
    format!("Completed {} item(s).", summary.succeeded + summary.skipped)
}
