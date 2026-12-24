use std::sync::Arc;
use std::time::Duration;

use gpui::{TestAppContext, VisualTestContext, WindowVisibility};

use super::import_opened_files;
use crate::covered::{UNWATCHED, WATCHED};
use crate::platform::HeldFiles;
use crate::test_support::{rig, Rig, Tree};

fn wait_for_titles(rig: &Rig, expected: usize, cx: &mut TestAppContext) {
    for _ in 0..400 {
        cx.run_until_parked();
        rig.drain(cx);
        if cx.read(|cx| rig.link.parts.titles.read(cx).value.titles.len()) == expected {
            return;
        }
        std::thread::sleep(Duration::from_millis(5));
    }
    assert_eq!(
        cx.read(|cx| rig.link.parts.titles.read(cx).value.titles.len()),
        expected
    );
}

#[gpui::test]
fn opened_files_reach_session_titles_before_and_after_launch(cx: &mut TestAppContext) {
    let rig = rig(cx);
    let initial = rig.wav("launch-first");
    let later = rig.wav("launch-second");
    let held = Arc::new(HeldFiles::default());
    held.hold(vec![initial]);

    cx.update(|cx| {
        import_opened_files(rig.link.clone(), Arc::clone(&held), cx);
    });
    wait_for_titles(&rig, 1, cx);

    held.hold(vec![later]);
    wait_for_titles(&rig, 2, cx);
}

fn main_window(rig: &Rig, cx: &mut TestAppContext) -> VisualTestContext {
    cx.update(|cx| {
        gpui_base::init(cx);
        super::open_main(
            &super::LaunchIdentity {
                identifier: "test.abb".into(),
                product_name: "ABB".into(),
            },
            rig.link.clone(),
            Arc::default(),
            cx,
        );
    });
    cx.run_until_parked();
    let window = cx.read(|cx| cx.windows()[0]);
    VisualTestContext::from_window(window, cx)
}

fn redraws_during(wait: Duration, cx: &mut VisualTestContext) -> u64 {
    let before = Tree::last_drawn(cx).frame;
    cx.executor().advance_clock(wait);
    cx.run_until_parked();
    Tree::last_drawn(cx).frame - before
}

#[gpui::test]
fn a_covered_window_keeps_its_controls_current_until_it_is_shown_again(cx: &mut TestAppContext) {
    let rig = rig(cx);
    let mut cx = main_window(&rig, cx);
    Tree::read(&mut cx);
    assert_eq!(redraws_during(UNWATCHED, &mut cx), 0);

    cx.simulate_visibility_change(WindowVisibility::Hidden);
    cx.simulate_visibility_change(WindowVisibility::Visible);
    cx.simulate_visibility_change(WindowVisibility::Hidden);
    for _ in 0..3 {
        assert_eq!(redraws_during(WATCHED, &mut cx), 1, "one redraw per wait");
    }

    cx.simulate_visibility_change(WindowVisibility::Visible);
    redraws_during(WATCHED, &mut cx);
    assert_eq!(
        redraws_during(UNWATCHED, &mut cx),
        0,
        "a shown window rests"
    );
}

#[gpui::test]
fn close_and_quit_hold_the_window_during_export_review(cx: &mut TestAppContext) {
    use crate::shell::QuitApp;
    let rig = rig(cx);
    rig.submit_collision();
    let mut visual = main_window(&rig, cx);
    assert!(!visual.simulate_close());
    visual.run_until_parked();
    assert_eq!(
        visual.pending_prompt().expect("close prompt").0,
        "Exports are still running"
    );
    visual.simulate_prompt_answer("Keep Open");
    visual.run_until_parked();
    assert!(rig.link.bridge.accepts_work());
    visual.dispatch_action(QuitApp);
    visual.run_until_parked();
    assert_eq!(
        visual.pending_prompt().expect("quit prompt").0,
        "Exports are still running"
    );
    visual.simulate_prompt_answer("Keep Open");
    visual.run_until_parked();
    assert!(rig.link.bridge.accepts_work());
    cx.quit();
    assert!(!rig.link.bridge.accepts_work());
}
