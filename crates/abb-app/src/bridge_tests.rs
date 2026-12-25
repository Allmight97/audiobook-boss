use abb_engine::app_settings::SettingsStatus;
use std::path::Path;

use abb_engine::session::{
    MetadataField, MoveDirection, SessionIntent, SessionOutcome, SessionReply, SessionUpdate,
};
use abb_engine::{AppError, AppErrorEnvelope, EngineEvent};
use gpui::TestAppContext;

use crate::link::{EDIT_LOST_NOTICE, SAVE_RUNNING_NOTICE};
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

    let invalid_draft = SessionReply {
        outcome: SessionOutcome::DraftRejected {
            message: Some("Bad date.".into()),
        },
        update: SessionUpdate::default(),
    };
    cx.update(|cx| rig.link.apply_reply(invalid_draft, cx));
    assert_eq!(refusal(&rig, cx).as_deref(), Some("Bad date."));

    cx.update(|cx| rig.link.dismiss_refusal(cx));
    let superseded = SessionReply {
        outcome: SessionOutcome::Superseded,
        update: SessionUpdate::default(),
    };
    cx.update(|cx| rig.link.apply_reply(superseded, cx));
    assert_eq!(refusal(&rig, cx), None);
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
