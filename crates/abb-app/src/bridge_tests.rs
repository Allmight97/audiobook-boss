use abb_engine::app_settings::SettingsStatus;
use std::path::Path;

use abb_engine::session::{
    InputNotice, MetadataField, MoveDirection, SelectionModifiers, SessionIntent, SessionOutcome,
    SessionReply, SessionUpdate,
};
use abb_engine::{AppError, AppErrorEnvelope, EngineEvent};
use gpui::TestAppContext;

use crate::link::{EDIT_LOST_NOTICE, SAVE_RUNNING_NOTICE};
use crate::quit::{Quit, QuitInput};
use crate::test_support::{notifications, rig, Rig};

fn titles_revision(event: &EngineEvent) -> Option<u64> {
    match event {
        EngineEvent::Session(update) => update.titles.as_ref().map(|titles| titles.revision),
        EngineEvent::WorkOperations(_)
        | EngineEvent::Settings(_)
        | EngineEvent::QuitPressAgain { .. } => None,
    }
}

fn reply_titles_revision(reply: &SessionReply) -> u64 {
    reply
        .update
        .titles
        .as_ref()
        .expect("the reply carries titles")
        .revision
}

fn apply_events(rig: &Rig, events: Vec<EngineEvent>, cx: &mut TestAppContext) {
    cx.update(|cx| {
        for event in events {
            rig.link.apply_event(event, cx);
        }
    });
}

fn titles_count(rig: &Rig, cx: &TestAppContext) -> usize {
    cx.read(|cx| rig.link.parts.titles.read(cx).value.titles.len())
}

fn refusal(rig: &Rig, cx: &TestAppContext) -> Option<String> {
    cx.read(|cx| rig.link.notices.read(cx).refusal.clone())
}

#[gpui::test]
fn an_event_before_its_reply_leaves_the_reply_nothing_to_change(cx: &mut TestAppContext) {
    let rig = rig(cx);
    let seen = notifications(&rig.link.parts.titles, cx);
    let book = rig.wav("book");
    let reply = rig.import(&[book]);
    let events = rig.events();
    let newest = events
        .iter()
        .filter_map(titles_revision)
        .max()
        .expect("an import event");

    apply_events(&rig, events, cx);
    let after_events = seen.get();
    assert_eq!(titles_count(&rig, cx), 1);
    assert!(reply_titles_revision(&reply) <= newest);

    cx.update(|cx| rig.link.apply_reply(reply, cx));
    assert_eq!(seen.get(), after_events);
    assert_eq!(
        cx.read(|cx| rig.link.parts.titles.read(cx).revision),
        newest
    );
}

#[gpui::test]
fn events_older_than_an_applied_reply_are_dropped(cx: &mut TestAppContext) {
    let rig = rig(cx);
    let seen = notifications(&rig.link.parts.titles, cx);
    let book = rig.wav("book");
    let reply = rig.import(&[book]);
    let applied = reply_titles_revision(&reply);

    cx.update(|cx| rig.link.apply_reply(reply, cx));
    assert_eq!(seen.get(), 1);
    assert_eq!(titles_count(&rig, cx), 1);

    let events = rig.events();
    assert!(events
        .iter()
        .filter_map(titles_revision)
        .all(|revision| revision <= applied));
    apply_events(&rig, events, cx);
    assert_eq!(seen.get(), 1);
    assert_eq!(
        cx.read(|cx| rig.link.parts.titles.read(cx).revision),
        applied
    );
}

#[gpui::test]
fn an_inline_reply_updates_its_part_without_any_event(cx: &mut TestAppContext) {
    let rig = rig(cx);
    let (alpha, beta) = (rig.wav("alpha"), rig.wav("beta"));
    rig.import(&[alpha, beta]);
    rig.drain(cx);
    let second = cx.read(|cx| {
        rig.link.parts.titles.read(cx).value.titles[1]
            .anchor
            .label
            .clone()
    });
    let title_id = cx.read(|cx| {
        rig.link.parts.titles.read(cx).value.titles[1]
            .anchor
            .input_id
            .clone()
    });

    let reply = rig.reply(SessionIntent::MoveFile {
        title_id,
        direction: MoveDirection::Up,
    });
    assert_eq!(reply.outcome, SessionOutcome::Applied);
    cx.update(|cx| rig.link.apply_reply(reply, cx));

    let first = cx.read(|cx| {
        rig.link.parts.titles.read(cx).value.titles[0]
            .anchor
            .label
            .clone()
    });
    assert_eq!(first, second);
}

fn genre(rig: &Rig, cx: &TestAppContext) -> String {
    cx.read(|cx| {
        rig.link
            .parts
            .metadata
            .read(cx)
            .value
            .form
            .fields
            .iter()
            .find(|field| field.field == MetadataField::Genre)
            .map(|field| field.value.clone())
            .expect("a genre field")
    })
}

fn binding(rig: &Rig, cx: &TestAppContext) -> u64 {
    cx.read(|cx| rig.link.parts.metadata.read(cx).value.binding)
}

#[gpui::test]
async fn a_field_edit_sent_just_before_submit_lands_first(cx: &mut TestAppContext) {
    let rig = rig(cx);
    let book = rig.wav("book");
    rig.import(&[book]);
    rig.drain(cx);
    let binding = binding(&rig, cx);

    let (edit, submit) = cx.update(|cx| {
        let edit = rig.link.dispatch_session(
            SessionIntent::SetField {
                binding,
                field: MetadataField::Genre,
                value: "Mystery".to_string(),
            },
            cx,
        );
        (edit, rig.link.dispatch_session(SessionIntent::Submit, cx))
    });
    edit.await;
    submit.await;
    rig.settle();
    rig.drain(cx);

    assert_eq!(genre(&rig, cx), "Mystery");
    assert_ne!(refusal(&rig, cx).as_deref(), Some(EDIT_LOST_NOTICE));
}

#[gpui::test]
async fn refusals_reach_the_notice_and_a_superseded_reply_stays_silent(cx: &mut TestAppContext) {
    let rig = rig(cx);
    let (alpha, beta) = (rig.wav("alpha"), rig.wav("beta"));
    rig.import(&[alpha, beta]);
    rig.drain(cx);
    let stale = binding(&rig, cx).wrapping_sub(1);

    cx.update(|cx| {
        rig.link.dispatch_session(
            SessionIntent::SetField {
                binding: stale,
                field: MetadataField::Genre,
                value: "x".into(),
            },
            cx,
        )
    })
    .await;
    assert_eq!(refusal(&rig, cx).as_deref(), Some(EDIT_LOST_NOTICE));

    let error = AppErrorEnvelope::from(AppError::General("The disk is full.".into()));
    let rejected = SessionReply {
        outcome: SessionOutcome::Rejected {
            error: error.clone(),
        },
        update: SessionUpdate::default(),
    };
    cx.update(|cx| rig.link.apply_reply(rejected, cx));
    assert_eq!(refusal(&rig, cx), Some(error.message));

    let save_running = SessionReply {
        outcome: SessionOutcome::DraftRejected { message: None },
        update: SessionUpdate::default(),
    };
    cx.update(|cx| rig.link.apply_reply(save_running, cx));
    assert_eq!(refusal(&rig, cx).as_deref(), Some(SAVE_RUNNING_NOTICE));

    cx.update(|cx| rig.link.dismiss_refusal(cx));
    let superseded = SessionReply {
        outcome: SessionOutcome::Superseded,
        update: SessionUpdate::default(),
    };
    cx.update(|cx| rig.link.apply_reply(superseded, cx));
    assert_eq!(refusal(&rig, cx), None);
}

#[gpui::test]
async fn an_invalid_draft_refuses_a_selection_change_with_its_reason(cx: &mut TestAppContext) {
    let rig = rig(cx);
    let (alpha, beta) = (rig.wav("alpha"), rig.wav("beta"));
    rig.import(&[alpha, beta]);
    rig.drain(cx);
    let ids: Vec<String> = cx.read(|cx| {
        rig.link
            .parts
            .titles
            .read(cx)
            .value
            .titles
            .iter()
            .map(|title| title.anchor.input_id.clone())
            .collect()
    });
    let select = |title_id: &String| SessionIntent::SelectFile {
        title_id: title_id.clone(),
        modifiers: SelectionModifiers::default(),
    };
    cx.update(|cx| rig.link.dispatch_session(select(&ids[0]), cx))
        .await;
    rig.settle();
    rig.drain(cx);
    let binding = binding(&rig, cx);
    cx.update(|cx| {
        rig.link.dispatch_session(
            SessionIntent::SetField {
                binding,
                field: MetadataField::Date,
                value: "soon".into(),
            },
            cx,
        )
    })
    .await;

    cx.update(|cx| rig.link.dispatch_session(select(&ids[1]), cx))
        .await;

    let reason = refusal(&rig, cx).expect("the selection change was refused");
    assert_ne!(reason, SAVE_RUNNING_NOTICE);
    assert_ne!(reason, EDIT_LOST_NOTICE);
}

fn titles_notice(rig: &Rig, cx: &TestAppContext) -> Option<InputNotice> {
    cx.read(|cx| rig.link.parts.titles.read(cx).value.notice.clone())
}

#[gpui::test]
fn importing_only_a_picture_reports_no_supported_files(cx: &mut TestAppContext) {
    let rig = rig(cx);
    let picture = rig.file("cover.jpg", &abb_test_fixtures::media::minimal_jpg_bytes());
    let reply = rig.import(&[picture]);
    cx.update(|cx| rig.link.apply_reply(reply, cx));

    let notice = titles_notice(&rig, cx);
    assert!(
        matches!(notice, Some(InputNotice::NoSupportedFiles { .. })),
        "{notice:?}"
    );
    assert_eq!(titles_count(&rig, cx), 0);
}

#[gpui::test]
fn importing_beside_an_unreadable_path_reports_the_skipped_path(cx: &mut TestAppContext) {
    let rig = rig(cx);
    let book = rig.wav("book");
    let missing = rig.folder.path().join("missing.wav");
    let reply = rig.import(&[book, missing.clone()]);
    cx.update(|cx| rig.link.apply_reply(reply, cx));

    let notice = titles_notice(&rig, cx);
    let Some(InputNotice::SkippedPaths { skipped }) = &notice else {
        panic!("expected the skipped path notice, got {notice:?}");
    };
    assert_eq!(skipped.len(), 1);
    assert_eq!(skipped[0].path, missing.display().to_string());
    assert_eq!(titles_count(&rig, cx), 1);
}

#[gpui::test]
fn an_exit_no_hold_saw_settles_the_engine_first(cx: &mut TestAppContext) {
    let rig = rig(cx);
    let open = |rig: &Rig| rig.link.bridge.accepts_work();
    assert!(open(&rig));
    rig.link.settle_unheld_exit(&Quit::default());
    assert!(!open(&rig));
}

#[gpui::test]
fn an_exit_after_the_held_quit_settles_nothing_again(cx: &mut TestAppContext) {
    let rig = rig(cx);
    let quit = Quit::default();
    quit.advance(QuitInput::Request, |_| Ok(()));
    quit.commit_exit();

    rig.link.settle_unheld_exit(&quit);

    assert!(rig.link.bridge.accepts_work());
}

fn source_files(dir: &Path) -> Vec<(String, String)> {
    let mut files = Vec::new();
    for entry in std::fs::read_dir(dir).expect("the source folder") {
        let path = entry.expect("a source entry").path();
        if path.is_dir() {
            files.extend(source_files(&path));
        } else if path.extension().is_some_and(|extension| extension == "rs") {
            let name = path
                .file_name()
                .expect("a file name")
                .to_string_lossy()
                .into_owned();
            files.push((name, std::fs::read_to_string(&path).expect("a source file")));
        }
    }
    files
}

#[test]
fn only_the_bridge_reaches_the_engine_and_nothing_bypasses_intent_order() {
    let files = source_files(&Path::new(env!("CARGO_MANIFEST_DIR")).join("src"));
    assert!(files.iter().any(|(name, _)| name == "bridge.rs"));
    let awaited = [
        [".session", "_dispatch("].concat(),
        [".settings", "_dispatch("].concat(),
    ];
    let begins = [
        [".session", "_begin("].concat(),
        [".settings", "_begin("].concat(),
    ];
    for (name, text) in &files {
        for needle in &awaited {
            assert!(!text.contains(needle.as_str()), "{name} calls {needle}");
        }
        if name == "bridge.rs" || name.ends_with("_tests.rs") {
            continue;
        }
        for needle in &begins {
            assert!(!text.contains(needle.as_str()), "{name} calls {needle}");
        }
        let names_engine = text
            .split(|c: char| !(c.is_alphanumeric() || c == '_'))
            .any(|word| word == "Engine");
        assert!(!names_engine, "{name} holds the engine outside the bridge");
    }
}

#[test]
fn the_bridge_blocks_on_its_runtime_while_the_main_thread_has_entered_it() {
    let folder = tempfile::TempDir::new().expect("temp dir");
    let bridge = crate::test_support::bridge(folder.path());
    let _entered = bridge.enter();

    let settings = bridge.settings_snapshot();
    let settled = bridge.shutdown_within(crate::quit::SHUTDOWN_WAIT);

    assert!(matches!(settings.status, SettingsStatus::Current));
    assert_eq!(settled, Some(abb_engine::ShutdownOutcome::Settled));
}

fn find_m4b(dir: &Path) -> Option<std::path::PathBuf> {
    for entry in std::fs::read_dir(dir).ok()? {
        let path = entry.ok()?.path();
        if path.is_dir() {
            if let Some(found) = find_m4b(&path) {
                return Some(found);
            }
        } else if path.extension().and_then(|ext| ext.to_str()) == Some("m4b") {
            return Some(path);
        }
    }
    None
}

#[gpui::test]
async fn encode_with_an_output_folder_produces_an_m4b_file(cx: &mut TestAppContext) {
    let rig = rig(cx);
    let book = rig.wav("book");
    let out_dir = rig.folder.path().join("exported");
    std::fs::create_dir_all(&out_dir).expect("output dir");

    let imported = rig.import(&[book]);
    cx.update(|cx| rig.link.apply_reply(imported, cx));

    cx.update(|cx| {
        rig.link.dispatch_session(
            SessionIntent::SetOutputDirectory {
                directory: out_dir.to_string_lossy().into_owned(),
            },
            cx,
        )
    })
    .await;
    rig.settle();
    rig.drain(cx);

    cx.update(|cx| rig.link.dispatch_session(SessionIntent::Submit, cx))
        .await;
    rig.settle();
    rig.drain(cx);

    let output = find_m4b(&out_dir).expect("an exported .m4b file in the output folder");
    let bytes = std::fs::metadata(&output).expect("output metadata").len();
    assert!(bytes > 0, "exported file {} is empty", output.display());
    assert!(
        matches!(
            cx.read(|cx| rig.link.parts.output.read(cx).value.submission.clone()),
            Some(abb_engine::session::SubmissionStatus::Submitted { .. })
        ),
        "submission status should record Submitted"
    );
}
