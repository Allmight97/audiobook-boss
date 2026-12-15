use std::rc::Rc;

use abb_engine::RunningWork;
use gpui::{TestAppContext, VisualTestContext};

use super::{ask_to_quit, install, Shell};
use crate::quit::{Quit, QuitAction, QuitInput};
use crate::test_support::rig;
use crate::workspace::WorkspaceView;

#[gpui::test]
fn quit_prompt_opens_even_when_requested_inside_a_window_lease(cx: &mut TestAppContext) {
    let rig = rig(cx);
    let quit = Rc::new(Quit::default());
    let shell = Shell {
        link: rig.link.clone(),
        quit: Rc::clone(&quit),
    };
    cx.update(|cx| install(shell.clone(), "AudioBook Boss", cx));
    let link = rig.link.clone();
    let window = cx.add_window(|window, cx| WorkspaceView::new(link, window, cx));
    let mut cx = VisualTestContext::from_window(window.into(), cx);
    cx.run_until_parked();

    let running = RunningWork {
        exports: 1,
        ..RunningWork::default()
    };
    let action = quit.advance(QuitInput::Request, |_| Err(running.clone()));
    assert_eq!(action, QuitAction::Ask(running.clone()));

    cx.update(|_, cx| ask_to_quit(&shell, &running, cx));
    cx.run_until_parked();

    assert!(
        cx.has_pending_prompt(),
        "the quit prompt must open after the window lease ends"
    );
    let (message, detail) = cx.pending_prompt().expect("pending prompt text");
    assert_eq!(message, "Exports are still running");
    assert!(detail.contains("1 export is still running"), "{detail}");

    cx.simulate_prompt_answer("Keep Open");
    cx.run_until_parked();
    assert!(!cx.has_pending_prompt());
    assert_eq!(
        quit.advance(QuitInput::Request, |_| Err(running.clone())),
        QuitAction::Ask(running)
    );
}

#[test]
fn edit_menu_targets_text_input_actions() {
    use gpui_base::input::{Copy, Cut, Paste, Redo, SelectAll, Undo};
    let expected: [&dyn gpui::Action; 6] = [&Undo, &Redo, &Cut, &Copy, &Paste, &SelectAll];
    let menus = super::menus("ABB");
    let actions = menus[1]
        .items
        .iter()
        .filter_map(|item| match item {
            gpui::MenuItem::Action { action, .. } => Some(action.as_ref()),
            gpui::MenuItem::Separator
            | gpui::MenuItem::Submenu(_)
            | gpui::MenuItem::SystemMenu(_) => None,
        })
        .collect::<Vec<_>>();
    assert_eq!(actions.len(), expected.len());
    for (actual, expected) in actions.into_iter().zip(expected) {
        assert!(actual.partial_eq(expected), "{}", actual.name());
    }
}

#[gpui::test]
async fn missing_prompt_does_not_choose_quit_anyway(cx: &mut TestAppContext) {
    let answer = cx.update(|cx| {
        super::ask(
            "Settings not saved",
            "Save failed",
            "Retry",
            "Quit Anyway",
            cx,
        )
    });
    assert_eq!(answer.await, None);
}
