use abb_engine::work_runtime::{
    ActiveStatus, ChildCounts, ChildJobSnapshot, ChildJobStatus, OperationId, OperationLogEntry,
    OperationSnapshot, OperationState, ProgressSnapshot, TitleCancel, WorkOperationsSnapshot,
    WorkProgressStage,
};
use gpui::{AppContext, Entity, Modifiers, TestAppContext, VisualTestContext};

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
