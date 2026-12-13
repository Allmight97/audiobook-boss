use abb_engine::work_runtime::{
    ActiveStatus, ChildCounts, ChildEnd, ChildJobSnapshot, ChildJobStatus, FinishedStatus,
    OperationId, OperationLogEntry, OperationSnapshot, OperationState, ProgressSnapshot,
    TitleCancel, WorkOperationsSnapshot, WorkProgressStage,
};
use gpui::{AppContext, Entity, Modifiers, TestAppContext, VisualTestContext};

use super::timing::{
    child_status_text, format_elapsed, format_eta_remaining, operation_eta,
    operation_progress_text, operation_status_text,
};
use super::StatusAndWorkPanel;
use crate::store::offer;
use crate::test_support::{rig, Rig};
use crate::ui::cover_cache::CoverCache;

fn open_panel(
    rig: &Rig,
    cx: &mut TestAppContext,
) -> (Entity<StatusAndWorkPanel>, VisualTestContext) {
    let link = rig.link.clone();
    let covers = cx.update(|cx| cx.new(|_| CoverCache::new(link.clone())));
    let window = cx.add_window(|window, cx| StatusAndWorkPanel::new(link, covers, window, cx));
    let view = window.root(cx).expect("status panel");
    let cx = VisualTestContext::from_window(window.into(), cx);
    cx.run_until_parked();
    (view, cx)
}

fn active_operation() -> OperationSnapshot {
    OperationSnapshot {
        operation_id: OperationId("op-1".into()),
        sequence: 1,
        revision: 1,
        kind: Default::default(),
        state: OperationState::Active {
            status: ActiveStatus::Running,
            started_at_ms: Some(1),
        },
        title: "Export Dune".into(),
        cancellable: true,
        progress: ProgressSnapshot {
            stage: WorkProgressStage::Converting,
            percentage: 40.0,
            message: "Encoding chapter 2".into(),
            eta_seconds: None,
        },
        children: vec![ChildJobSnapshot {
            child_job_id: "child-1".into(),
            operation_id: OperationId("op-1".into()),
            label: "Dune".into(),
            status: ChildJobStatus::Running {
                started_at_ms: 1,
                cancel: TitleCancel::Offered,
            },
            progress: ProgressSnapshot {
                stage: WorkProgressStage::Converting,
                percentage: 40.0,
                message: "Encoding".into(),
                eta_seconds: None,
            },
            source_path: None,
            input_index: Some(0),
            input_id: None,
            source_input_ids: Vec::new(),
            job_id: None,
            message: None,
            supplemental_warning: None,
            warnings: Vec::new(),
            output_update: None,
        }],
        counts: ChildCounts {
            running: 1,
            queued: 0,
            completed: 0,
            skipped: 0,
            failed: 0,
            cancelled: 0,
        },
        log_tail: vec![OperationLogEntry {
            message: "Started FFmpeg".into(),
            stage: Some(WorkProgressStage::Converting),
            child_job_id: Some("child-1".into()),
        }],
    }
}

#[gpui::test]
fn status_panel_toggles_queue_rows_and_work_center_details(cx: &mut TestAppContext) {
    let rig = rig(cx);
    let (_view, mut cx) = open_panel(&rig, cx);
    let op = active_operation();
    let snapshot = WorkOperationsSnapshot {
        revision: u64::MAX,
        order: vec![op.operation_id.clone()],
        operations: vec![op],
        concurrency_locked: true,
    };
    cx.update(|_, cx| offer(&rig.link.work, snapshot, cx));
    cx.run_until_parked();

    assert!(cx.debug_bounds("status-panel").is_some());
    assert!(cx.debug_bounds("queue-toggle").is_some());
    assert!(cx.debug_bounds("queue-job-row").is_none());

    let toggle = cx.debug_bounds("queue-toggle").expect("queue toggle");
    cx.simulate_click(toggle.center(), Modifiers::none());
    cx.run_until_parked();
    assert!(cx.debug_bounds("queue-job-row").is_some());

    assert!(cx.debug_bounds("work-details-panel").is_none());
    let details = cx
        .debug_bounds("work-details-toggle")
        .expect("work details toggle");
    cx.simulate_click(details.center(), Modifiers::none());
    cx.run_until_parked();
    assert!(cx.debug_bounds("work-details-panel").is_some());
}

fn offer_operation(rig: &Rig, cx: &mut VisualTestContext, op: OperationSnapshot, revision: u64) {
    let snapshot = WorkOperationsSnapshot {
        revision,
        order: vec![op.operation_id.clone()],
        operations: vec![op],
        concurrency_locked: true,
    };
    cx.update(|_, cx| offer(&rig.link.work, snapshot, cx));
    cx.run_until_parked();
}

fn with_eta(mut op: OperationSnapshot) -> OperationSnapshot {
    op.progress.eta_seconds = Some(192.4);
    op.children[0].progress.eta_seconds = Some(3725.0);
    op
}

fn finished(mut op: OperationSnapshot) -> OperationSnapshot {
    op.state = OperationState::Finished {
        status: FinishedStatus::Completed,
        started_at_ms: Some(1_000),
        finished_at_ms: 126_400,
        cancel_requested: false,
    };
    op.cancellable = false;
    op.progress.percentage = 100.0;
    op.progress.eta_seconds = Some(5.0);
    op.children[0].status = ChildJobStatus::Completed {
        end: ChildEnd {
            started_at_ms: Some(1_000),
            finished_at_ms: Some(62_000),
            cancel_requested: false,
        },
        output_path: None,
    };
    op
}

#[test]
fn eta_and_elapsed_text_match_the_work_center_format() {
    assert_eq!(format_eta_remaining(0.0), "00:00 left");
    assert_eq!(format_eta_remaining(-4.0), "00:00 left");
    assert_eq!(format_eta_remaining(65.4), "01:05 left");
    assert_eq!(format_eta_remaining(3725.0), "1:02:05 left");
    assert_eq!(format_eta_remaining(f64::NAN), "00:00 left");
    assert_eq!(
        format_elapsed(Some(0), Some(125_400)).as_deref(),
        Some("02:05")
    );
    assert_eq!(format_elapsed(None, Some(125_400)), None);
}

#[test]
fn running_work_shows_eta_and_finished_work_shows_wall_time() {
    let running = with_eta(active_operation());
    assert_eq!(operation_status_text(&running), "Converting");
    assert_eq!(
        operation_progress_text(running.progress.percentage, operation_eta(&running)),
        "40% · 03:12 left"
    );
    assert_eq!(
        child_status_text(&running.children[0]),
        "Running (40.0%) · 1:02:05 left"
    );

    let done = finished(running);
    assert_eq!(operation_status_text(&done), "Complete in 02:05");
    assert_eq!(
        operation_progress_text(done.progress.percentage, operation_eta(&done)),
        "100%"
    );
    assert_eq!(child_status_text(&done.children[0]), "Complete in 01:01");
}

#[gpui::test]
fn the_panels_show_eta_while_running_and_drop_it_when_finished(cx: &mut TestAppContext) {
    let rig = rig(cx);
    let (_view, mut cx) = open_panel(&rig, cx);
    offer_operation(&rig, &mut cx, with_eta(active_operation()), 10);
    assert!(cx.debug_bounds("status-eta").is_some());
    assert!(cx.debug_bounds("work-eta").is_some());

    offer_operation(&rig, &mut cx, finished(with_eta(active_operation())), 11);
    assert!(cx.debug_bounds("status-eta").is_none());
    assert!(cx.debug_bounds("work-eta").is_none());
    assert!(cx.debug_bounds("work-progress-value").is_some());
    assert!(cx.debug_bounds("work-status").is_some());
}

#[gpui::test]
fn start_processing_is_disabled_while_a_batch_runs(cx: &mut TestAppContext) {
    let rig = rig(cx);
    let book = rig.wav("book");
    let imported = rig.import(&[book]);
    cx.update(|cx| rig.link.apply_reply(imported, cx));
    let (_view, mut cx) = open_panel(&rig, cx);
    assert!(cx.debug_bounds("encode-enabled").is_some());

    offer_operation(&rig, &mut cx, active_operation(), 10);
    assert!(cx.debug_bounds("encode-disabled").is_some());
    assert!(cx.debug_bounds("encode-enabled").is_none());

    offer_operation(&rig, &mut cx, finished(active_operation()), 11);
    assert!(cx.debug_bounds("encode-enabled").is_some());
}

#[test]
fn child_cancel_requires_explicit_offered_capability() {
    use super::status_section::child_cancellable;
    assert!(child_cancellable(&ChildJobStatus::Queued {
        position: 1,
        of: 1,
        cancel: TitleCancel::Offered,
    }));
    assert!(child_cancellable(&ChildJobStatus::Running {
        started_at_ms: 0,
        cancel: TitleCancel::Offered,
    }));
    assert!(!child_cancellable(&ChildJobStatus::Queued {
        position: 1,
        of: 1,
        cancel: TitleCancel::Unavailable,
    }));
    assert!(!child_cancellable(&ChildJobStatus::Running {
        started_at_ms: 0,
        cancel: TitleCancel::Unavailable,
    }));
    assert!(!child_cancellable(&ChildJobStatus::Running {
        started_at_ms: 0,
        cancel: TitleCancel::Requested,
    }));
    assert!(!child_cancellable(&ChildJobStatus::Cancelled(ChildEnd {
        started_at_ms: None,
        finished_at_ms: None,
        cancel_requested: true,
    })));
}
