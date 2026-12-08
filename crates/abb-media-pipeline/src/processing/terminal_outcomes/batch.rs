use crate::errors::{MediaError, Result};
use crate::processing::{
    classify_run_terminal, summarize_result_statuses, ProcessResultEntry, RunTerminalClass,
};

pub(in crate::processing) fn batch_results(
    results: Vec<ProcessResultEntry>,
) -> Result<Vec<ProcessResultEntry>> {
    let summary = summarize_result_statuses(results.iter().map(|entry| entry.status));
    if classify_run_terminal(&summary) == RunTerminalClass::Cancelled {
        return Err(MediaError::cancelled());
    }
    Ok(results)
}
