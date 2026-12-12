use abb_engine::session::SessionUpdate;
use gpui::{AppContext, TestAppContext};

use super::{NoticeStore, Part, SessionParts};
use crate::test_support::{bridge, notifications};

fn first_snapshot() -> SessionUpdate {
    let folder = tempfile::TempDir::new().expect("temp dir");
    bridge(folder.path()).session_snapshot()
}

#[test]
fn a_part_takes_only_a_newer_revision() {
    let mut titles = first_snapshot().titles.expect("titles part");
    titles.revision = 5;
    let mut part = Part::new(titles.clone());

    titles.revision = 5;
    titles.order_locked = !part.value.order_locked;
    assert!(!part.accept(titles.clone()));
    titles.revision = 4;
    assert!(!part.accept(titles.clone()));
    assert_eq!(part.revision, 5);
    assert_ne!(part.value.order_locked, titles.order_locked);

    titles.revision = 6;
    assert!(part.accept(titles.clone()));
    assert_eq!(part.revision, 6);
    assert_eq!(part.value.order_locked, titles.order_locked);
}

#[gpui::test]
fn an_update_notifies_only_the_parts_it_advances(cx: &mut TestAppContext) {
    let initial = first_snapshot();
    let parts = cx.update(|cx| SessionParts::new(initial.clone(), cx).expect("all parts"));
    let titles_seen = notifications(&parts.titles, cx);
    let metadata_seen = notifications(&parts.metadata, cx);
    let selection_seen = notifications(&parts.selection, cx);

    let mut titles = initial.titles.clone().expect("titles part");
    titles.revision += 1;
    let mut stale_metadata = initial.metadata.clone().expect("metadata part");
    stale_metadata.binding += 1;
    cx.update(|cx| {
        parts.apply_session_update(
            SessionUpdate {
                titles: Some(titles.clone()),
                metadata: Some(stale_metadata),
                ..SessionUpdate::default()
            },
            cx,
        );
    });

    assert_eq!(titles_seen.get(), 1);
    assert_eq!(metadata_seen.get(), 0);
    assert_eq!(selection_seen.get(), 0);
    cx.read(|cx| {
        assert_eq!(parts.titles.read(cx).revision, titles.revision);
        let metadata = &parts.metadata.read(cx).value;
        assert_eq!(
            metadata.binding,
            initial.metadata.as_ref().expect("metadata").binding
        );
    });

    cx.update(|cx| {
        parts.apply_session_update(
            SessionUpdate {
                titles: Some(titles),
                ..SessionUpdate::default()
            },
            cx,
        );
    });
    assert_eq!(titles_seen.get(), 1);
}

#[gpui::test]
fn a_first_snapshot_missing_a_part_is_refused(cx: &mut TestAppContext) {
    let mut initial = first_snapshot();
    initial.lookup = None;
    let refused = cx.update(|cx| SessionParts::new(initial, cx).err());
    assert_eq!(
        refused.as_deref(),
        Some("The engine's first snapshot has no lookup.")
    );
}

#[test]
fn only_the_latest_quit_reminder_ends_it() {
    let mut notices = NoticeStore::default();
    let first = notices.remind_of_quit(1500);
    let second = notices.remind_of_quit(1500);
    assert!(!notices.end_quit_reminder(first));
    assert_eq!(notices.quit_reminder, Some(1500));
    assert!(notices.end_quit_reminder(second));
    assert_eq!(notices.quit_reminder, None);
}

#[gpui::test]
fn a_quit_reminder_clears_after_its_window(cx: &mut TestAppContext) {
    let notices = cx.new(|_| NoticeStore::default());
    cx.update(|cx| super::remind_of_quit(&notices, 1500, cx));
    cx.read(|cx| assert_eq!(notices.read(cx).quit_reminder, Some(1500)));
    cx.executor()
        .advance_clock(std::time::Duration::from_millis(1500));
    cx.read(|cx| assert_eq!(notices.read(cx).quit_reminder, None));
}
