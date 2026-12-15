use gpui::{
    div, prelude::*, Context, Entity, Modifiers, Render, SharedString, TestAppContext,
    VisualTestContext, Window,
};

use super::Dropdown;
use crate::test_support::press;
use crate::theme::LIGHT;

#[derive(Default)]
struct Harness {
    open: bool,
    chosen: Option<usize>,
}

impl Render for Harness {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let view = cx.entity().downgrade();
        let chooser = view.clone();
        let options = ["Auto", "1", "2"].map(SharedString::from).to_vec();
        div().size_full().p_4().child(
            Dropdown::new("jobs", "Number of Jobs", options, &LIGHT)
                .selected(self.chosen)
                .open(self.open)
                .on_toggle(move |open, _, cx| {
                    if view
                        .update(cx, |view, cx| {
                            view.open = open;
                            cx.notify();
                        })
                        .is_err()
                    {
                        log::debug!("the harness closed");
                    }
                })
                .on_choose(move |index, _, cx| {
                    if chooser
                        .update(cx, |view, cx| {
                            view.chosen = Some(index);
                            cx.notify();
                        })
                        .is_err()
                    {
                        log::debug!("the harness closed");
                    }
                }),
        )
    }
}

fn open(cx: &mut TestAppContext) -> (Entity<Harness>, VisualTestContext) {
    cx.update(gpui_base::init);
    let window = cx.add_window(|window, cx| {
        let harness = cx.new(|_| Harness::default());
        gpui_base::Root::new(harness, window, cx)
    });
    let view: Entity<Harness> = window
        .read_with(cx, |root, _| {
            root.view().clone().downcast().expect("the harness")
        })
        .expect("the window");
    let cx = VisualTestContext::from_window(window.into(), cx);
    cx.run_until_parked();
    (view, cx)
}

fn click(cx: &mut VisualTestContext, selector: &'static str) {
    cx.run_until_parked();
    let bounds = cx
        .debug_bounds(selector)
        .unwrap_or_else(|| panic!("{selector} is not shown"));
    cx.simulate_click(bounds.center(), Modifiers::none());
    cx.run_until_parked();
}

#[gpui::test]
fn choosing_an_option_reports_it_and_closes_the_menu(cx: &mut TestAppContext) {
    let (view, mut cx) = open(cx);
    assert!(cx.debug_bounds("dropdown-jobs-option-0").is_none());

    click(&mut cx, "dropdown-jobs");
    assert!(cx.read(|cx| view.read(cx).open));
    assert!(cx.debug_bounds("dropdown-jobs-option-2").is_some());

    click(&mut cx, "dropdown-jobs-option-2");
    assert_eq!(cx.read(|cx| view.read(cx).chosen), Some(2));
    assert!(!cx.read(|cx| view.read(cx).open));
    assert!(cx.debug_bounds("dropdown-jobs-option-2").is_none());
}

#[gpui::test]
fn the_keyboard_opens_moves_through_and_chooses_options(cx: &mut TestAppContext) {
    let (view, mut cx) = open(cx);
    press(&mut cx, "tab");
    press(&mut cx, "space");
    assert!(cx.read(|cx| view.read(cx).open), "Space opens the menu");
    press(&mut cx, "down");
    press(&mut cx, "down");
    press(&mut cx, "enter");
    assert_eq!(cx.read(|cx| view.read(cx).chosen), Some(2));
    assert!(!cx.read(|cx| view.read(cx).open));

    press(&mut cx, "enter");
    assert!(
        cx.read(|cx| view.read(cx).open),
        "focus returned to the trigger"
    );
    press(&mut cx, "up");
    press(&mut cx, "escape");
    assert!(!cx.read(|cx| view.read(cx).open));
    assert_eq!(
        cx.read(|cx| view.read(cx).chosen),
        Some(2),
        "Escape chooses nothing"
    );
    press(&mut cx, "space");
    assert!(
        cx.read(|cx| view.read(cx).open),
        "Escape returned focus to the trigger"
    );
}
