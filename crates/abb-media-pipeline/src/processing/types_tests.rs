use super::*;

#[test]
fn summary_counts_each_terminal_status() {
    let summary = summarize_result_statuses([
        ProcessResultStatus::Success,
        ProcessResultStatus::Skipped,
        ProcessResultStatus::Cancelled,
        ProcessResultStatus::Failed,
        ProcessResultStatus::Failed,
    ]);

    assert_eq!(
        summary,
        OperationResultSummary {
            total: 5,
            succeeded: 1,
            skipped: 1,
            cancelled: 1,
            failed: 2,
        }
    );
}

#[test]
fn terminal_classification_preserves_empty_single_and_mixed_classes() {
    use ProcessResultStatus::{Cancelled, Failed, Skipped, Success};
    for (statuses, class) in [
        (&[][..], RunTerminalClass::Empty),
        (&[Success], RunTerminalClass::Success),
        (&[Skipped], RunTerminalClass::Skipped),
        (&[Failed], RunTerminalClass::Failed),
        (&[Cancelled], RunTerminalClass::Cancelled),
        (&[Success, Skipped], RunTerminalClass::Mixed),
        (&[Cancelled, Failed], RunTerminalClass::Mixed),
        (&[Success, Failed, Skipped], RunTerminalClass::Mixed),
    ] {
        assert_eq!(
            classify_run_terminal(&summarize_result_statuses(statuses.iter().copied())),
            class,
            "{statuses:?}"
        );
    }
}
