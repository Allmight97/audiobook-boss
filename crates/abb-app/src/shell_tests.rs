use gpui::TestAppContext;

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

#[test]
fn app_menu_opens_with_about() {
    let menus = super::menus("ABB");
    let Some(gpui::MenuItem::Action { name, action, .. }) = menus[0].items.first() else {
        panic!("the app menu does not start with an action");
    };
    assert_eq!(name.as_ref(), "About ABB");
    assert!(action.partial_eq(&super::About));
}
