use std::cell::RefCell;
use std::rc::Rc;

use gpui::{
    div, prelude::*, Context, Entity, Focusable, Render, TestAppContext, VisualTestContext, Window,
};

use super::TextField;
use crate::theme::LIGHT;

struct Harness {
    field: TextField,
}

impl Render for Harness {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        div().size_full().child(self.field.render(&LIGHT))
    }
}

fn open(cx: &mut TestAppContext) -> (Entity<Harness>, Rc<RefCell<Vec<String>>>, VisualTestContext) {
    cx.update(gpui_base::init);
    let changes = Rc::new(RefCell::new(Vec::new()));
    let seen = Rc::clone(&changes);
    let window = cx.add_window(move |window, cx| {
        let field = TextField::new(
            "Book Title",
            "Title",
            move |value, _, _| seen.borrow_mut().push(value.to_string()),
            window,
            cx,
        );
        Harness { field }
    });
    let view = window.root(cx).expect("the harness view");
    let cx = VisualTestContext::from_window(window.into(), cx);
    cx.run_until_parked();
    (view, changes, cx)
}

fn value(view: &Entity<Harness>, cx: &mut VisualTestContext) -> String {
    cx.read(|cx| view.read(cx).field.value(cx).to_string())
}

#[gpui::test]
fn snapshot_text_reaches_an_idle_field_without_a_change_event(cx: &mut TestAppContext) {
    let (view, changes, mut cx) = open(cx);
    let synced = cx.update(|window, cx| {
        view.update(cx, |harness, cx| {
            harness.field.sync("The Hobbit", window, cx)
        })
    });
    assert!(synced);
    assert_eq!(value(&view, &mut cx), "The Hobbit");
    assert!(changes.borrow().is_empty());
    let again = cx.update(|window, cx| {
        view.update(cx, |harness, cx| {
            harness.field.sync("The Hobbit", window, cx)
        })
    });
    assert!(!again);
}

#[gpui::test]
fn typing_reports_changes_and_a_snapshot_never_clobbers_the_focused_field(cx: &mut TestAppContext) {
    let (view, changes, mut cx) = open(cx);
    cx.update(|window, cx| {
        let handle = view.read(cx).field.state().read(cx).focus_handle(cx);
        handle.focus(window, cx);
    });
    cx.simulate_input("Dune");
    cx.run_until_parked();
    assert_eq!(value(&view, &mut cx), "Dune");
    assert_eq!(changes.borrow().last().map(String::as_str), Some("Dune"));

    let synced = cx.update(|window, cx| {
        view.update(cx, |harness, cx| harness.field.sync("Stale", window, cx))
    });
    assert!(!synced);
    assert_eq!(value(&view, &mut cx), "Dune");
}
