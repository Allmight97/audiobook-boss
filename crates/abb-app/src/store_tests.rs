use std::rc::Rc;

use abb_engine::session::SessionUpdate;
use gpui::{AppContext, TestAppContext};

use super::{NoticeStore, Part};
use crate::test_support::bridge;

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

#[test]
fn readers_share_one_snapshot_until_a_newer_revision_arrives() {
    let mut titles = first_snapshot().titles.expect("titles part");
    titles.revision = 5;
    let mut part = Part::new(titles.clone());
    let first = part.value.clone();
    let second = part.value.clone();
    assert!(Rc::ptr_eq(&first, &second));

    assert!(!part.accept(titles.clone()));
    assert!(Rc::ptr_eq(&first, &part.value));

    titles.revision = 6;
    assert!(part.accept(titles));
    assert!(!Rc::ptr_eq(&first, &part.value));
    assert_eq!(first.revision, 5);
    assert_eq!(part.value.revision, 6);
}

#[test]
fn only_the_latest_quit_reminder_ends_it() {
    let mut notices = NoticeStore::default();
    let first = notices.remind_of_quit();
    let second = notices.remind_of_quit();
    assert!(!notices.end_quit_reminder(first));
    assert!(notices.quit_reminder);
    assert!(notices.end_quit_reminder(second));
    assert!(!notices.quit_reminder);
}

#[gpui::test]
fn a_quit_reminder_clears_after_its_window(cx: &mut TestAppContext) {
    let notices = cx.new(|_| NoticeStore::default());
    cx.update(|cx| super::remind_of_quit(&notices, 1500, cx));
    cx.read(|cx| assert!(notices.read(cx).quit_reminder));
    cx.executor()
        .advance_clock(std::time::Duration::from_millis(1500));
    cx.read(|cx| assert!(!notices.read(cx).quit_reminder));
}
