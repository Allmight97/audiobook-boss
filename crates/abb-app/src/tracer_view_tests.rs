use abb_engine::session::{InputNotice, SessionIntent, SubmissionStatus, SubmitRefusal};
use abb_engine::work_runtime::{
    ActiveStatus, ChildCounts, FinishedStatus, OperationId, OperationSnapshot, OperationState,
    ProgressSnapshot, WorkOperationsSnapshot, WorkProgressStage,
};
use gpui::{Entity, Modifiers, TestAppContext, VisualTestContext};

use super::{format_duration, notice_text, submission_text, title_rows, work_rows, TracerView};
use crate::store::offer;
use crate::test_support::{rig, Rig};

fn operation(id: &str, percentage: f32, message: &str, state: OperationState) -> OperationSnapshot {
    OperationSnapshot {
        operation_id: OperationId(id.to_string()),
        sequence: 1,
        revision: 1,
        kind: Default::default(),
        state,
        title: format!("Export {id}"),
        cancellable: true,
        progress: ProgressSnapshot {
            stage: WorkProgressStage::Converting,
            percentage,
            message: message.to_string(),
            eta_seconds: None,
        },
        children: Vec::new(),
        counts: ChildCounts::default(),
        log_tail: Vec::new(),
    }
}

fn running() -> OperationState {
    OperationState::Active {
        status: ActiveStatus::Running,
        started_at_ms: Some(1),
    }
}

fn work(revision: u64, operations: Vec<OperationSnapshot>) -> WorkOperationsSnapshot {
    WorkOperationsSnapshot {
        revision,
        order: operations
            .iter()
            .rev()
            .map(|op| op.operation_id.clone())
            .collect(),
        operations,
        concurrency_locked: false,
    }
}

#[test]
fn durations_read_like_the_solid_list() {
    assert_eq!(format_duration(0.0), "---");
    assert_eq!(format_duration(f64::NAN), "---");
    assert_eq!(format_duration(65.9), "1:05");
    assert_eq!(format_duration(3725.0), "1:02:05");
}

#[test]
fn work_rows_follow_the_order_and_offer_cancel_only_while_running() {
    let finished = OperationState::Finished {
        status: FinishedStatus::Completed,
        started_at_ms: Some(1),
        finished_at_ms: 2,
        cancel_requested: false,
    };
    let rows = work_rows(&work(
        3,
        vec![
            operation("a", 140.0, "", running()),
            operation("b", 50.0, "Encoding", finished),
        ],
    ));
    assert_eq!(rows.len(), 2);
    assert_eq!(rows[0].title, "Export b");
    assert_eq!(rows[0].message, "Encoding");
    assert!(!rows[0].cancellable);
    assert!((rows[0].fraction - 0.5).abs() < f32::EPSILON);
    assert_eq!(rows[1].message, "Converting");
    assert!(rows[1].cancellable);
    assert!((rows[1].fraction - 1.0).abs() < f32::EPSILON);
}

#[test]
fn input_notices_read_like_the_solid_banner() {
    assert_eq!(
        notice_text(&InputNotice::NoSupportedFiles {
            formats_text: "MP3 and WAV".into()
        }),
        "No supported audio files found. Please use MP3 and WAV files."
    );
    assert_eq!(
        notice_text(&InputNotice::DuplicatesOnly),
        "No new files added. All analyzed files were already in the list."
    );
}

fn open_view(rig: &Rig, cx: &mut TestAppContext) -> (Entity<TracerView>, VisualTestContext) {
    let link = rig.link.clone();
    let window = cx.add_window(|window, cx| TracerView::new(link, window, cx));
    let view = window.root(cx).expect("the tracer view");
    let cx = VisualTestContext::from_window(window.into(), cx);
    cx.run_until_parked();
    (view, cx)
}

fn shows(cx: &mut VisualTestContext, selector: &'static str) -> bool {
    cx.run_until_parked();
    cx.debug_bounds(selector).is_some()
}

#[gpui::test]
fn an_empty_session_invites_an_import_and_offers_no_encode(cx: &mut TestAppContext) {
    let rig = rig(cx);
    let (_view, mut cx) = open_view(&rig, cx);
    assert!(shows(&mut cx, "empty-list"));
    assert!(shows(&mut cx, "encode-disabled"));
    for absent in [
        "title-row",
        "input-notice",
        "work-row",
        "refusal-banner",
        "quit-reminder",
    ] {
        assert!(
            !shows(&mut cx, absent),
            "{absent} shows in an empty session"
        );
    }
}

#[gpui::test]
fn imported_titles_list_beside_the_skipped_path_notice(cx: &mut TestAppContext) {
    let rig = rig(cx);
    let book = rig.wav("book");
    let missing = rig.folder.path().join("missing.wav");
    let (_view, mut cx) = open_view(&rig, cx);
    let reply = rig.import(&[book, missing]);
    cx.update(|_, cx| rig.link.apply_reply(reply, cx));

    let rows = cx.read(|cx| title_rows(&rig.link.parts.titles.read(cx).value));
    assert_eq!(rows.len(), 1);
    assert_eq!((rows[0].files, rows[0].status), (1, "Ready"));
    assert_eq!(rows[0].duration, "0:01");
    let notice = cx.read(|cx| rig.link.parts.titles.read(cx).value.notice.clone());
    let text = notice_text(&notice.expect("a notice"));
    assert!(
        text.starts_with("Skipped what ABB could not read:\n"),
        "{text}"
    );
    assert!(text.contains("missing.wav"), "{text}");

    assert!(shows(&mut cx, "title-row"));
    assert!(shows(&mut cx, "input-notice"));
    assert!(shows(&mut cx, "encode-enabled"));
    assert!(!shows(&mut cx, "empty-list"));
}

#[gpui::test]
fn an_active_operation_shows_its_progress_and_cancel(cx: &mut TestAppContext) {
    let rig = rig(cx);
    let (_view, mut cx) = open_view(&rig, cx);
    let snapshot = work(u64::MAX, vec![operation("a", 25.0, "Encoding", running())]);
    cx.update(|_, cx| offer(&rig.link.work, snapshot, cx));

    assert!(shows(&mut cx, "work-row"));
    assert!(shows(&mut cx, "cancel-work"));
    let track = cx
        .debug_bounds("work-progress-track")
        .expect("a progress track");
    let fill = cx
        .debug_bounds("work-progress-fill")
        .expect("a progress fill");
    let ratio = f32::from(fill.size.width) / f32::from(track.size.width);
    assert!(
        (ratio - 0.25).abs() < 0.01,
        "the fill covers {ratio} of the track"
    );
}

#[gpui::test]
fn a_refusal_shows_until_dismissed(cx: &mut TestAppContext) {
    let rig = rig(cx);
    let (_view, mut cx) = open_view(&rig, cx);
    cx.update(|_, cx| {
        rig.link
            .refuse("That change couldn't be applied.".into(), cx)
    });
    assert!(shows(&mut cx, "refusal-banner"));

    let dismiss = cx
        .debug_bounds("dismiss-refusal")
        .expect("a dismiss button");
    cx.simulate_click(dismiss.center(), Modifiers::none());
    assert!(!shows(&mut cx, "refusal-banner"));
    assert_eq!(
        cx.read(|cx| rig.link.notices.read(cx).refusal.clone()),
        None
    );
}

#[gpui::test]
fn a_first_quit_press_shows_the_reminder(cx: &mut TestAppContext) {
    let rig = rig(cx);
    let (_view, mut cx) = open_view(&rig, cx);
    cx.update(|_, cx| crate::store::remind_of_quit(&rig.link.notices, 1500, cx));
    assert!(shows(&mut cx, "quit-reminder"));
}

#[gpui::test]
async fn encode_without_an_output_folder_shows_the_submission_refusal(cx: &mut TestAppContext) {
    let rig = rig(cx);
    let book = rig.wav("book");
    let (_view, mut cx) = open_view(&rig, cx);
    let imported = rig.import(&[book]);
    cx.update(|_, cx| rig.link.apply_reply(imported, cx));

    assert!(!shows(&mut cx, "submission-status"));
    let encode = cx
        .debug_bounds("encode-enabled")
        .expect("an enabled encode button");
    cx.simulate_click(encode.center(), Modifiers::none());
    rig.settle();
    cx.update(|_, cx| rig.link.drain_events(cx));
    cx.run_until_parked();

    let status = cx.read(|cx| rig.link.parts.output.read(cx).value.submission.clone());
    assert_eq!(
        status,
        Some(SubmissionStatus::Refused {
            reason: SubmitRefusal::NoOutputDirectory,
        })
    );
    assert_eq!(
        submission_text(&status.expect("submission status")),
        "Choose an output folder before encoding."
    );
    assert!(shows(&mut cx, "submission-status"));
}

#[gpui::test]
async fn encode_with_an_existing_output_shows_the_collision_review(cx: &mut TestAppContext) {
    let rig = rig(cx);
    let book = rig.wav("book");
    let out_dir = rig.folder.path().join("out");
    std::fs::create_dir_all(&out_dir).expect("output dir");
    let (_view, mut cx) = open_view(&rig, cx);
    let imported = rig.import(&[book]);
    cx.update(|_, cx| rig.link.apply_reply(imported, cx));

    let set_dir = cx.update(|_, cx| {
        rig.link.dispatch_session(
            SessionIntent::SetOutputDirectory {
                directory: out_dir.to_string_lossy().into_owned(),
            },
            cx,
        )
    });
    set_dir.await;
    rig.settle();
    cx.update(|_, cx| rig.link.drain_events(cx));

    let first = cx.update(|_, cx| rig.link.dispatch_session(SessionIntent::Submit, cx));
    first.await;
    rig.settle();
    cx.update(|_, cx| rig.link.drain_events(cx));

    let second = cx.update(|_, cx| rig.link.dispatch_session(SessionIntent::Submit, cx));
    second.await;
    rig.settle();
    cx.update(|_, cx| rig.link.drain_events(cx));

    assert!(shows(&mut cx, "collision-review"));
}
