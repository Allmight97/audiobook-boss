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
    cx.update(|window, cx| {
        view.update(cx, |harness, cx| {
            harness.field.sync("The Hobbit", window, cx)
        })
    });
    assert_eq!(value(&view, &mut cx), "The Hobbit");
    assert!(changes.borrow().is_empty());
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

fn typed_after(
    arrive: impl FnOnce(&Entity<Harness>, &mut VisualTestContext),
    cx: &mut TestAppContext,
) -> String {
    let (view, _changes, mut cx) = open(cx);
    cx.simulate_accessibility_activation();
    cx.update(|window, cx| {
        window.activate_window();
        view.update(cx, |harness, cx| harness.field.set("Old", window, cx));
    });
    cx.run_until_parked();
    arrive(&view, &mut cx);
    cx.run_until_parked();
    cx.simulate_input("New");
    value(&view, &mut cx)
}

fn focus(view: &Entity<Harness>, cx: &mut VisualTestContext) {
    cx.update(|window, cx| {
        let handle = view.read(cx).field.state().read(cx).focus_handle(cx);
        handle.focus(window, cx);
    });
    cx.run_until_parked();
}

#[gpui::test]
fn focus_from_an_accessibility_tool_selects_the_text_so_typing_replaces_it(
    cx: &mut TestAppContext,
) {
    assert_eq!(typed_after(focus, cx), "New");
}

#[gpui::test]
fn clicking_a_field_keeps_the_caret_where_it_was_put(cx: &mut TestAppContext) {
    let click = |_: &Entity<Harness>, cx: &mut VisualTestContext| {
        let far_right = gpui::point(gpui::px(200.0), gpui::px(14.0));
        cx.simulate_click(far_right, gpui::Modifiers::default());
    };
    assert_eq!(typed_after(click, cx), "OldNew");
}

#[gpui::test]
fn returning_to_the_window_does_not_select_what_was_being_typed(cx: &mut TestAppContext) {
    let leave_and_return = |view: &Entity<Harness>, cx: &mut VisualTestContext| {
        focus(view, cx);
        cx.simulate_input("Half");
        cx.deactivate_window();
        cx.run_until_parked();
        cx.update(|window, _| window.activate_window());
    };
    assert_eq!(typed_after(leave_and_return, cx), "HalfNew");
}
