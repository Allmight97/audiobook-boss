use abb_engine::processing::{OperationKind, OutputUpdate, OutputUpdateStatus};
use abb_engine::session::PreviewSnapshot;
use abb_engine::work_runtime::{
    ActiveStatus, ChildCounts, ChildEnd, ChildJobSnapshot, ChildJobStatus, FinishedStatus,
    OperationId, OperationSnapshot, OperationState, ProgressSnapshot, TitleCancel,
    WorkOperationsSnapshot, WorkProgressStage,
};
use gpui::{AppContext, Entity, TestAppContext, VisualTestContext};

use super::WorkPanel;
use crate::store::offer;
use crate::test_support::{click, rig, shows, Rig, Tree};
use crate::ui::cover_cache::CoverCache;

pub(super) fn open_card(
    rig: &Rig,
    cx: &mut TestAppContext,
) -> (Entity<WorkPanel>, VisualTestContext) {
    let link = rig.link.clone();
    let covers = cx.update(|cx| cx.new(|_| CoverCache::new(link.clone())));
    let window = cx.add_window(|window, cx| WorkPanel::new(link, covers, window, cx));
    let view = window.root(cx).expect("work card");
    let cx = VisualTestContext::from_window(window.into(), cx);
    cx.run_until_parked();
    (view, cx)
}

fn offer_work(rig: &Rig, cx: &mut VisualTestContext, operations: Vec<OperationSnapshot>) {
    cx.update(|_, cx| {
        let revision = rig.link.work.read(cx).value.revision + 1;
        let snapshot = WorkOperationsSnapshot {
            revision,
            order: ids(&operations),
            operations,
            concurrency_locked: true,
        };
        offer(&rig.link.work, snapshot, cx);
    });
    cx.run_until_parked();
}

fn ids(operations: &[OperationSnapshot]) -> Vec<OperationId> {
    operations
        .iter()
        .map(|op| op.operation_id.clone())
        .collect()
}

const END: ChildEnd = ChildEnd {
    started_at_ms: Some(1_000),
    finished_at_ms: Some(62_000),
    cancel_requested: false,
};

fn exported() -> ChildJobStatus {
    ChildJobStatus::Completed {
        end: END,
        output_path: Some("/library/book.m4b".into()),
    }
}

fn saved() -> ChildJobStatus {
    ChildJobStatus::Completed {
        end: END,
        output_path: None,
    }
}

fn converting() -> ChildJobStatus {
    ChildJobStatus::Running {
        started_at_ms: 1,
        cancel: TitleCancel::Offered,
    }
}

fn waiting() -> ChildJobStatus {
    ChildJobStatus::Queued {
        position: 1,
        of: 1,
        cancel: TitleCancel::Offered,
    }
}

fn progress(
    stage: WorkProgressStage,
    percentage: f32,
    eta_seconds: Option<f64>,
) -> ProgressSnapshot {
    ProgressSnapshot {
        stage,
        percentage,
        message: String::new(),
        eta_seconds,
    }
}

fn title(index: usize, label: &str, status: ChildJobStatus, percentage: f32) -> ChildJobSnapshot {
    ChildJobSnapshot {
        child_job_id: format!("input-{index}"),
        operation_id: OperationId("op-1".into()),
        label: label.into(),
        status,
        progress: progress(WorkProgressStage::Converting, percentage, None),
        input_index: Some(index),
        input_id: None,
        source_input_ids: Vec::new(),
        job_id: None,
        message: None,
        supplemental_warning: None,
        warnings: Vec::new(),
        output_update: None,
    }
}

fn job(id: &str, name: &str, titles: Vec<ChildJobSnapshot>) -> OperationSnapshot {
    let mut counts = ChildCounts::default();
    for title in &titles {
        *match title.status {
            ChildJobStatus::Queued { .. } => &mut counts.queued,
            ChildJobStatus::Running { .. } => &mut counts.running,
            ChildJobStatus::Completed { .. } => &mut counts.completed,
            ChildJobStatus::Skipped(_) => &mut counts.skipped,
            ChildJobStatus::Cancelled(_) => &mut counts.cancelled,
            ChildJobStatus::Failed(_) => &mut counts.failed,
        } += 1;
    }
    let overall = titles
        .iter()
        .map(|title| title.progress.percentage)
        .sum::<f32>();
    let overall = overall / titles.len().max(1) as f32;
    OperationSnapshot {
        operation_id: OperationId(id.into()),
        sequence: 1,
        revision: 1,
        kind: OperationKind::ProcessingBatch,
        state: OperationState::Active {
            status: ActiveStatus::Running,
            started_at_ms: Some(1),
        },
        title: name.into(),
        cancellable: true,
        progress: progress(WorkProgressStage::Converting, overall, None),
        children: titles,
        counts,
    }
}

fn finished(mut op: OperationSnapshot, status: FinishedStatus) -> OperationSnapshot {
    op.state = OperationState::Finished {
        status,
        started_at_ms: Some(1_000),
        finished_at_ms: 126_400,
        cancel_requested: false,
    };
    op.cancellable = false;
    op.progress.percentage = 100.0;
    op
}

fn failed_title(index: usize, label: &str) -> ChildJobSnapshot {
    let mut failed = title(index, label, ChildJobStatus::Failed(END), 100.0);
    failed.message = Some("The source file ends early, at 3:12:44 of 19:40:11.".into());
    failed
}

fn warned_title(index: usize, label: &str) -> ChildJobSnapshot {
    let mut warned = title(index, label, exported(), 100.0);
    warned.warnings = vec!["The source cover is too large and was omitted.".into()];
    warned
}

pub(crate) fn a_batch_under_way() -> OperationSnapshot {
    let mut titles = vec![
        title(0, "Dracula", exported(), 100.0),
        title(1, "Emma", exported(), 100.0),
        title(2, "Persuasion", exported(), 100.0),
        warned_title(3, "Middlemarch"),
        failed_title(4, "The Moonstone"),
        title(5, "Frankenstein", converting(), 62.0),
        title(6, "Jane Eyre", converting(), 48.0),
        title(7, "Little Women", converting(), 31.0),
        title(8, "Treasure Island", converting(), 9.0),
        title(9, "Walden", waiting(), 0.0),
        title(10, "Kim", waiting(), 0.0),
        title(11, "Ivanhoe", waiting(), 0.0),
    ];
    for (title, eta) in titles[5..9].iter_mut().zip([190.0, 462.0, 665.0, 3725.0]) {
        title.progress.eta_seconds = Some(eta);
    }
    job("op-1", "Dracula + 11 more", titles)
}

pub(crate) fn a_finished_history() -> WorkOperationsSnapshot {
    let mut batch = a_batch_under_way();
    for title in &mut batch.children[5..] {
        title.status = exported();
        title.progress.percentage = 100.0;
        title.progress.eta_seconds = None;
    }
    let batch = finished(
        job("op-1", &batch.title, batch.children),
        FinishedStatus::Mixed,
    );
    let mut save = finished(
        job(
            "op-2",
            "Metadata save (1 file)",
            vec![title(0, "Emma.m4b", saved(), 100.0)],
        ),
        FinishedStatus::Completed,
    );
    save.kind = OperationKind::MetadataSave;
    let single = finished(
        job(
            "op-3",
            "Kidnapped",
            vec![title(0, "Kidnapped", exported(), 100.0)],
        ),
        FinishedStatus::Completed,
    );
    let operations = vec![batch, save, single];
    WorkOperationsSnapshot {
        revision: 100,
        order: ids(&operations),
        operations,
        concurrency_locked: false,
    }
}

pub(crate) fn full_history() -> WorkOperationsSnapshot {
    let operations: Vec<_> = (0..20)
        .map(|index| {
            let name = format!("Export {}", index + 1);
            let titles = vec![warned_title(0, &name)];
            finished(
                job(&format!("op-{index}"), &name, titles),
                FinishedStatus::Completed,
            )
        })
        .collect();
    WorkOperationsSnapshot {
        revision: 100,
        order: ids(&operations),
        operations,
        concurrency_locked: false,
    }
}

fn says_all(tree: &Tree, texts: &[&str]) {
    for text in texts {
        assert!(tree.says(text), "{text} is not on the card");
    }
}

#[gpui::test]
fn a_running_job_shows_working_and_failed_titles_and_folds_the_rest(cx: &mut TestAppContext) {
    let rig = rig(cx);
    let (_card, mut cx) = open_card(&rig, cx);
    offer_work(&rig, &mut cx, vec![a_batch_under_way()]);
    let tree = Tree::read(&mut cx);
    says_all(
        &tree,
        &[
            "Dracula + 11 more",
            "5 of 12 finished",
            "The Moonstone",
            "The source file ends early, at 3:12:44 of 19:40:11.",
            "62% · 03:10 left",
            "9% · 1:02:05 left",
            "Exported with a warning",
            "The source cover is too large and was omitted.",
            "3 waiting",
            "Walden, Kim, Ivanhoe",
            "3 exported",
            "1 failed",
            "1 warning",
            "4 running",
        ],
    );
    for name in ["Cancel Frankenstein", "Cancel All in Dracula + 11 more"] {
        assert!(tree.find("Button", name).is_some(), "{name}");
    }
    assert!(tree.find("Button", "Cancel Walden").is_none());
}

#[gpui::test]
fn unfolding_waiting_titles_offers_each_its_own_cancel(cx: &mut TestAppContext) {
    let rig = rig(cx);
    let (_card, mut cx) = open_card(&rig, cx);
    let titles = vec![
        title(0, "Walden", waiting(), 0.0),
        title(1, "Kim", waiting(), 0.0),
    ];
    offer_work(&rig, &mut cx, vec![job("op-1", "Walden + 1 more", titles)]);
    assert!(!shows(&mut cx, "cancel-title"));
    click(&rig, &mut cx, "toggle-fold");
    let tree = Tree::read(&mut cx);
    assert!(tree.find("Button", "Cancel Walden").is_some());
    assert!(tree.find("Button", "Cancel Kim").is_some());
}

#[gpui::test]
fn only_an_offered_cancel_gets_a_button(cx: &mut TestAppContext) {
    let rig = rig(cx);
    let (_card, mut cx) = open_card(&rig, cx);
    let refusing = |cancel| ChildJobStatus::Running {
        started_at_ms: 1,
        cancel,
    };
    let titles = vec![
        title(0, "Walden", refusing(TitleCancel::Requested), 10.0),
        title(1, "Kim", refusing(TitleCancel::Unavailable), 10.0),
        title(2, "Ivanhoe", refusing(TitleCancel::Offered), 10.0),
    ];
    offer_work(&rig, &mut cx, vec![job("op-1", "Walden + 2 more", titles)]);
    let tree = Tree::read(&mut cx);
    assert!(tree.says("Cancelling"));
    assert!(tree.find("Button", "Cancel Walden").is_none());
    assert!(tree.find("Button", "Cancel Kim").is_none());
    assert!(tree.find("Button", "Cancel Ivanhoe").is_some());
}

#[gpui::test]
fn a_single_title_job_is_one_line_with_its_stage_and_one_cancel(cx: &mut TestAppContext) {
    let rig = rig(cx);
    let (_card, mut cx) = open_card(&rig, cx);
    let mut single = job("op-1", "Dune", vec![title(0, "Dune", converting(), 40.0)]);
    single.progress.eta_seconds = Some(192.4);
    offer_work(&rig, &mut cx, vec![single]);
    let tree = Tree::read(&mut cx);
    says_all(&tree, &["Dune", "Converting", "40% · 03:12 left"]);
    assert!(!shows(&mut cx, "work-details-toggle"));
    let cancels = tree
        .nodes
        .iter()
        .filter(|node| node.name.starts_with("Cancel"));
    assert_eq!(cancels.count(), 1);
}

#[gpui::test]
fn finished_jobs_close_unless_a_title_failed(cx: &mut TestAppContext) {
    let rig = rig(cx);
    let (_card, mut cx) = open_card(&rig, cx);
    let history = a_finished_history();
    offer_work(&rig, &mut cx, history.operations.clone());
    let tree = Tree::read(&mut cx);
    says_all(
        &tree,
        &[
            "11 exported",
            "· 1 failed",
            "· took 02:05",
            "Saved",
            "Exported",
            "Failed",
        ],
    );
    assert!(shows(&mut cx, "work-details"));

    offer_work(&rig, &mut cx, history.operations[1..].to_vec());
    assert!(!shows(&mut cx, "work-details"));
    let tree = Tree::read(&mut cx);
    let reveal = format!("{}: Kidnapped", crate::platform::REVEAL_ACTION);
    assert!(tree.find("Button", &reveal).is_some());
}

#[gpui::test]
fn a_finished_job_never_reads_as_no_progress(cx: &mut TestAppContext) {
    let rig = rig(cx);
    let (_card, mut cx) = open_card(&rig, cx);
    let failed = job(
        "op-1",
        "The Moonstone",
        vec![failed_title(0, "The Moonstone")],
    );
    offer_work(
        &rig,
        &mut cx,
        vec![finished(failed, FinishedStatus::Failed)],
    );
    let tree = Tree::read(&mut cx);
    says_all(
        &tree,
        &[
            "Failed",
            "The source file ends early, at 3:12:44 of 19:40:11.",
        ],
    );
    let texts = tree
        .nodes
        .iter()
        .map(|node| format!("{}{}", node.name, node.value));
    let stale: Vec<_> = texts
        .filter(|text| text.contains('%') || text.contains("Ready"))
        .collect();
    assert_eq!(stale, Vec::<String>::new());
}

#[gpui::test]
fn a_preview_runs_in_the_card_and_cancels_as_a_preview(cx: &mut TestAppContext) {
    let rig = rig(cx);
    let (_card, mut cx) = open_card(&rig, cx);
    let mut output = cx.read(|cx| (*rig.link.parts.output.read(cx).value).clone());
    output.revision += 1;
    output.preview_run = Some(PreviewSnapshot {
        operation: job("run-1", "Dune", vec![title(0, "Dune", converting(), 40.0)]),
        open_ready: false,
        cover: None,
    });
    cx.update(|_, cx| offer(&rig.link.parts.output, output, cx));
    let tree = Tree::read(&mut cx);
    assert!(tree.says("Preview of Dune"));
    assert!(tree.find("Button", "Cancel Preview of Dune").is_some());
    click(&rig, &mut cx, "cancel-work");
    let refused = cx.read(|cx| rig.link.notices.read(cx).refusal.clone());
    assert_eq!(refused, None, "the export canceller never saw the preview");
}

#[gpui::test]
fn an_idle_card_says_what_can_start(cx: &mut TestAppContext) {
    let rig = rig(cx);
    let (_card, mut cx) = open_card(&rig, cx);
    assert!(Tree::read(&mut cx).says("Add a book to begin."));
    let imported = rig.import(&[rig.wav("book")]);
    cx.update(|_, cx| rig.link.apply_reply(imported, cx));
    assert!(Tree::read(&mut cx).says("1 title ready to export."));
}

#[gpui::test]
fn start_processing_remains_available_after_submission_is_accepted(cx: &mut TestAppContext) {
    let rig = rig(cx);
    let imported = rig.import(&[rig.wav("book")]);
    cx.update(|cx| rig.link.apply_reply(imported, cx));
    let (_card, mut cx) = open_card(&rig, cx);
    assert!(shows(&mut cx, "encode-enabled"));
    offer_work(&rig, &mut cx, vec![a_batch_under_way()]);
    assert!(shows(&mut cx, "encode-enabled"));
    offer_work(&rig, &mut cx, a_finished_history().operations);
    assert!(shows(&mut cx, "encode-enabled"));
}

#[gpui::test]
fn full_history_keeps_the_editor_and_the_work_card_on_screen(cx: &mut TestAppContext) {
    let rig = rig(cx);
    let (_, mut cx) = crate::test_support::open_workspace(&rig, cx);
    cx.update(|_, cx| offer(&rig.link.work, full_history(), cx));
    cx.run_until_parked();
    let editor = cx.debug_bounds("metadata-panel").expect("metadata-panel");
    let work = cx.debug_bounds("work-card").expect("work-card");
    let viewport = cx.debug_bounds("left-column").expect("left-column");
    assert!(work.bottom() <= viewport.bottom(), "{work:?} {viewport:?}");
    assert!(editor.top() < work.top());
    assert!(work.size.height <= gpui::px(300.), "{work:?}");
}

#[gpui::test]
fn a_finished_export_keeps_every_diagnostic_behind_its_disclosure(cx: &mut TestAppContext) {
    let rig = rig(cx);
    let (_card, mut cx) = open_card(&rig, cx);
    let mut warned = warned_title(0, "Dune");
    warned.supplemental_warning = Some("Missing PDF".into());
    warned.output_update = Some(OutputUpdate {
        revision: 2,
        status: OutputUpdateStatus::Failed {
            message: "Tags could not be saved".into(),
        },
    });
    let op = finished(job("op-1", "Dune", vec![warned]), FinishedStatus::Completed);
    offer_work(&rig, &mut cx, vec![op]);
    assert!(Tree::read(&mut cx).says("Exported with a warning"));
    assert!(!shows(&mut cx, "title-warning"));
    click(&rig, &mut cx, "work-details-toggle");
    says_all(
        &Tree::read(&mut cx),
        &[
            "The source cover is too large and was omitted.",
            "Missing PDF",
            "Output metadata update failed. Tags could not be saved",
        ],
    );
}

#[gpui::test]
fn the_card_shows_the_exporting_books_cover_until_it_finishes(cx: &mut TestAppContext) {
    let rig = rig(cx);
    let (card, mut cx) = open_card(&rig, cx);
    let requested = |cx: &mut VisualTestContext, address: &str| {
        let covers = card.read_with(cx, |card, _| card.covers().clone());
        covers.read_with(cx, |covers, _| covers.entry(address).is_some())
    };
    let exporting = job("op-1", "Dune", vec![title(0, "Dune", converting(), 40.0)]);
    let address = abb_engine::session::export_cover(&exporting)
        .expect("running title")
        .address;
    assert!(!requested(&mut cx, &address));
    offer_work(&rig, &mut cx, vec![exporting.clone()]);
    assert!(requested(&mut cx, &address));
    let done = finished(exporting, FinishedStatus::Completed);
    assert_eq!(abb_engine::session::export_cover(&done), None);
}
