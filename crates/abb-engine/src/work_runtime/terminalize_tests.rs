use super::snapshot::new_processing_snapshot;
use super::state::WorkRuntimeState;
use super::state_tests::{identified, payload_titles};
use super::{OperationId, WorkProgressStage};
use crate::test_cases::support::work_status::{
    active, finished, finished_at, finished_at_of, kind,
};
use crate::work_runtime::{ActiveStatus, FinishedStatus};
use abb_media_pipeline::processing::summarize_result_statuses;
use abb_media_pipeline::processing::{
    EventStage, ProcessCommandResult, ProcessResultEntry, ProcessResultStatus, ProgressEvent,
};

fn accepted_state() -> (WorkRuntimeState, OperationId) {
    let mut state = WorkRuntimeState::default();
    let operation_id = OperationId("op-1".to_string());
    state.insert_operation(new_processing_snapshot(
        operation_id.clone(),
        1,
        "Batch encode (2 files)".to_string(),
        &identified(
            payload_titles(&["/tmp/first.m4b".to_string(), "/tmp/second.m4b".to_string()]),
            &["input-1", "input-2"],
        ),
    ));
    (state, operation_id)
}

fn event(stage: EventStage, message: &str) -> ProgressEvent {
    ProgressEvent {
        stage,
        percentage: 0.0,
        message: message.to_string(),
        current_file: None,
        eta_seconds: None,
        job_id: Some("job-1".to_string()),
        input_index: Some(0),
    }
}

fn entry(input_index: usize, status: ProcessResultStatus) -> ProcessResultEntry {
    ProcessResultEntry {
        input_index,
        status,
        message: format!("item {input_index}"),
        error: None,
        output_path: None,
        supplemental_warning: None,
        warnings: Vec::new(),
        job_id: Some(format!("job-{input_index}")),
    }
}

#[test]
fn a_processing_run_keeps_a_title_cancel_request_and_an_inline_run_clears_it() {
    let (mut state, operation_id) = accepted_state();
    state.mark_running(&operation_id, 100).expect("running");
    state
        .request_child_cancel(&operation_id, "input-0")
        .expect("cancel first title");
    let result = ProcessCommandResult::new(vec![
        entry(0, ProcessResultStatus::Cancelled),
        entry(1, ProcessResultStatus::Success),
    ]);
    let processing = state
        .complete_from_process_result(&operation_id, &result, 200)
        .expect("complete");
    assert!(processing.children[0].status.cancel_requested());

    let (mut state, operation_id) = accepted_state();
    state.mark_running(&operation_id, 100).expect("running");
    state
        .request_child_cancel(&operation_id, "input-0")
        .expect("cancel first title");
    let summary = summarize_result_statuses([ProcessResultStatus::Cancelled; 2]);
    let terminals = [
        (0, ProcessResultStatus::Cancelled, "stopped".to_string()),
        (1, ProcessResultStatus::Cancelled, "stopped".to_string()),
    ];
    let inline = state
        .complete_from_summary(&operation_id, &summary, &terminals, 200)
        .expect("complete");
    assert!(inline
        .children
        .iter()
        .all(|child| !child.status.cancel_requested()));
}

#[test]
fn an_aborted_run_keeps_finished_titles_and_stamps_the_rest() {
    let (mut state, operation_id) = accepted_state();
    state.mark_running(&operation_id, 100).expect("running");
    let done = event(EventStage::Completed, "done");
    state
        .apply_progress_event(&operation_id, &done, 150)
        .expect("first title completes");

    let failed = state
        .fail(&operation_id, "disk full".to_string(), 300)
        .expect("fail");
    assert_eq!(finished(&failed), Some(FinishedStatus::Failed));
    assert_eq!(kind(&failed.children[0]), "completed");
    assert_eq!(finished_at_of(&failed.children[0]), Some(150));
    assert_eq!(kind(&failed.children[1]), "failed");
    assert_eq!(finished_at_of(&failed.children[1]), Some(300));
    assert!(!failed.children[1].status.cancel_requested());
}

#[test]
fn a_single_title_cancel_event_mirrors_the_stage_and_leaves_the_export_running() {
    let mut state = WorkRuntimeState::default();
    let operation_id = OperationId("single-cancelled".to_string());
    state.insert_operation(new_processing_snapshot(
        operation_id.clone(),
        1,
        "Book".to_string(),
        &payload_titles(&["/tmp/only.m4b".to_string()]),
    ));
    state.mark_running(&operation_id, 150).expect("running");
    let cancelled = event(EventStage::Cancelled, "Processing was cancelled");

    let snapshot = state
        .apply_progress_event(&operation_id, &cancelled, 1_000)
        .expect("progress");

    assert_eq!(active(&snapshot), Some(ActiveStatus::Running));
    assert_eq!(snapshot.progress.stage, WorkProgressStage::Cancelled);
    assert_eq!(kind(&snapshot.children[0]), "cancelled");
}

#[test]
fn cancelling_an_accepted_operation_turns_active_unstarted_and_then_ends_cancelled() {
    let (mut state, operation_id) = accepted_state();

    let requested = state.request_cancel(&operation_id).expect("request cancel");
    assert_eq!(active(&requested), Some(ActiveStatus::Cancelling));
    assert!(requested.state.started_at_ms().is_none());

    let cancelled = state
        .cancel(&operation_id, "Cancelled.".to_string(), 200)
        .expect("terminalize");
    assert_eq!(finished(&cancelled), Some(FinishedStatus::Cancelled));
    assert!(cancelled.state.cancel_requested());
    assert_eq!(finished_at(&cancelled), Some(200));
}
