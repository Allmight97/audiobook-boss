use gpui::{TestAppContext, VisualTestContext};

use crate::test_support::{click, open_workspace, rig, settle_view, unreachable_controls};
use crate::test_support::{Rig, Tree};

fn with_books(names: &[&str], cx: &mut TestAppContext) -> (Rig, VisualTestContext) {
    let rig = rig(cx);
    let paths: Vec<_> = names.iter().map(|name| rig.wav(name)).collect();
    let (_view, mut cx) = open_workspace(&rig, cx);
    let reply = rig.import(&paths);
    cx.update(|_, cx| rig.link.apply_reply(reply, cx));
    settle_view(&rig, &mut cx);
    (rig, cx)
}

fn names(tree: &Tree, role: &str) -> Vec<String> {
    let with_role = tree.nodes.iter().filter(|node| node.role == role);
    with_role.map(|node| node.name.clone()).collect()
}

#[gpui::test]
fn each_book_has_its_own_named_controls_and_its_own_text(cx: &mut TestAppContext) {
    let (rig, mut cx) = with_books(&["First", "Second"], cx);
    click(&rig, &mut cx, "title-row-1");
    let tree = Tree::read(&mut cx);
    for name in ["First", "Second"] {
        for control in ["Remove", "Audio settings for", "Move"] {
            let named = |node: &&crate::test_support::Node| {
                node.name.starts_with(control) && node.name.contains(name)
            };
            assert!(
                tree.nodes.iter().any(|node| named(&node)),
                "{control} {name} in {:?}",
                names(&tree, "Button")
            );
        }
        let row = tree.find("ListBoxOption", name).expect("the book's row");
        assert_eq!(row.selected, name == "Second");
    }
    for text in ["First", "Second"] {
        assert!(tree.says(text), "{text} is readable");
    }
    for text in [
        "Select files and press Start Processing.",
        "Choose an output folder to preview the path.",
    ] {
        assert!(tree.says(text), "{text}");
    }
    let details = "705.6 kbps · 44.1 kHz · Mono · PCM S16LE";
    let rows = tree.nodes.iter().filter(|node| node.value == details);
    assert_eq!(rows.count(), 2, "equal text in two rows is read twice");
}

#[gpui::test]
fn metadata_fields_are_named_and_report_what_they_hold(cx: &mut TestAppContext) {
    let (rig, mut cx) = with_books(&["First"], cx);
    click(&rig, &mut cx, "title-row-0");
    let tree = Tree::read(&mut cx);
    let title = tree
        .find("TextInput", "Book Title")
        .unwrap_or_else(|| panic!("{:?}", names(&tree, "TextInput")));
    assert_eq!(title.value, "First");
    assert!(tree.find("MultilineTextInput", "Description").is_some());
}

#[gpui::test]
fn the_indexer_key_is_never_readable(cx: &mut TestAppContext) {
    let rig = rig(cx);
    let (view, mut cx) = open_workspace(&rig, cx);
    click(&rig, &mut cx, "open-settings");
    let typed = "not-a-real-key";
    let modal = cx.read(|cx| view.read(cx).settings_modal.clone());
    cx.update(|window, cx| {
        let field = modal.read(cx).indexer_api_key_field().state().clone();
        field.update(cx, |state, cx| state.set_value(typed, window, cx));
    });
    let tree = Tree::read(&mut cx);
    assert!(tree.find("PasswordInput", "Indexer API key").is_some());
    assert!(!format!("{tree:?}").contains(typed));
}

#[gpui::test]
fn a_control_without_a_name_is_reported(cx: &mut TestAppContext) {
    let (_rig, mut cx) = with_books(&[], cx);
    let mut tree = Tree::read(&mut cx);
    assert_eq!(unreachable_controls(&tree), Vec::<String>::new());
    let button = tree.nodes.iter_mut().find(|node| node.role == "Button");
    button.expect("a button").name = "×".into();
    tree.nodes
        .push(tree.find("Button", "Settings").expect("settings").clone());
    tree.tab_stops += 100;
    assert_eq!(unreachable_controls(&tree).len(), 3);
}
