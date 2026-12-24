use std::cell::RefCell;
use std::rc::Rc;

use gpui::{
    div, prelude::*, px, Context, Entity, FocusHandle, Focusable as _, Modifiers, MouseButton,
    Render, TestAppContext, VisualTestContext, Window,
};
use gpui_base::FocusTrapElement as _;

use super::text_field::TextField;
use super::{button, selectable_text, styled_button, Tone};
use crate::test_support::{press, primary};
use crate::theme::LIGHT;

type Pressed = Rc<RefCell<Vec<&'static str>>>;

struct Harness {
    field: TextField,
    root: FocusHandle,
    trap: FocusHandle,
    trapped: bool,
    pressed: Pressed,
}

impl Harness {
    fn pressing(&self, id: &'static str, tone: Tone) -> gpui_base::Button {
        let pressed = Rc::clone(&self.pressed);
        button(id, id, tone, &LIGHT).on_click(move |_, _, _| pressed.borrow_mut().push(id))
    }
}

impl Render for Harness {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        let dialog = div()
            .id("dialog")
            .flex()
            .gap(px(8.0))
            .child(self.pressing("first", Tone::Primary))
            .child(styled_button("off", "off", Tone::Secondary, false, &LIGHT))
            .child(self.pressing("second", Tone::Secondary));
        let dialog = if self.trapped {
            dialog.focus_trap("trap", &self.trap).into_any_element()
        } else {
            dialog.into_any_element()
        };
        div()
            .track_focus(&self.root)
            .size_full()
            .flex()
            .flex_col()
            .gap(px(8.0))
            .p(px(8.0))
            .child(
                div()
                    .debug_selector(|| "note".into())
                    .w(px(240.0))
                    .child(selectable_text("note", "alpha beta", LIGHT.text_primary)),
            )
            .child(self.pressing("behind", Tone::Secondary))
            .child(self.field.render(&LIGHT))
            .child(dialog)
    }
}

fn open(trapped: bool, cx: &mut TestAppContext) -> (Entity<Harness>, Pressed, VisualTestContext) {
    cx.update(gpui_base::init);
    let pressed = Pressed::default();
    let log = Rc::clone(&pressed);
    let window = cx.add_window(move |window, cx| {
        let harness = cx.new(|cx| Harness {
            field: TextField::new("Book Title", "Title", |_, _, _| {}, window, cx),
            root: cx.focus_handle(),
            trap: cx.focus_handle(),
            trapped,
            pressed: log,
        });
        gpui_base::Root::new(harness, window, cx)
    });
    let view: Entity<Harness> = window
        .read_with(cx, |root, _| {
            root.view().clone().downcast().expect("the harness")
        })
        .expect("the window");
    let cx = VisualTestContext::from_window(window.into(), cx);
    cx.run_until_parked();
    (view, pressed, cx)
}

#[gpui::test]
fn space_and_enter_press_the_focused_button_once_and_tab_skips_disabled(cx: &mut TestAppContext) {
    let (_, pressed, mut cx) = open(false, cx);
    for key in [
        "tab", "space", "enter", "tab", "tab", "space", "tab", "space",
    ] {
        press(&mut cx, key);
    }
    assert_eq!(*pressed.borrow(), ["behind", "behind", "first", "second"]);
}

#[gpui::test]
fn tab_and_shift_tab_stay_inside_an_open_dialog(cx: &mut TestAppContext) {
    let (view, pressed, mut cx) = open(true, cx);
    cx.update(|window, cx| {
        let trap = view.read(cx).trap.clone();
        trap.focus(window, cx);
    });
    for key in [
        "tab",
        "space",
        "tab",
        "space",
        "tab",
        "space",
        "shift-tab",
        "space",
    ] {
        press(&mut cx, key);
    }
    assert_eq!(*pressed.borrow(), ["first", "second", "first", "second"]);
}

#[gpui::test]
fn copy_takes_the_selected_text_and_then_the_focused_field(cx: &mut TestAppContext) {
    let (view, _, mut cx) = open(false, cx);
    cx.update(|window, cx| {
        let root = view.read(cx).root.clone();
        root.focus(window, cx);
    });
    let note = cx.debug_bounds("note").expect("the note");
    let from = note.left_center() + gpui::point(px(1.0), px(0.0));
    let to = note.right_center() - gpui::point(px(1.0), px(0.0));
    cx.simulate_mouse_down(from, MouseButton::Left, Modifiers::default());
    cx.simulate_mouse_move(to, Some(MouseButton::Left), Modifiers::default());
    cx.simulate_mouse_up(to, MouseButton::Left, Modifiers::default());
    cx.simulate_keystrokes(&primary("c"));
    let copied = cx.update(|_, cx| cx.read_from_clipboard().and_then(|item| item.text()));
    assert_eq!(copied.as_deref(), Some("alpha beta"));

    cx.update(|window, cx| {
        view.update(cx, |harness, cx| {
            harness.field.set("The Hobbit", window, cx);
            let focus = harness.field.state().read(cx).focus_handle(cx);
            focus.focus(window, cx);
        })
    });
    cx.simulate_keystrokes(&format!("{} {}", primary("a"), primary("c")));
    let copied = cx.update(|_, cx| cx.read_from_clipboard().and_then(|item| item.text()));
    assert_eq!(copied.as_deref(), Some("The Hobbit"));
}
