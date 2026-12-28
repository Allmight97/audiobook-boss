use abb_engine::session::RestartOffer;
use abb_engine::work_runtime::OperationId;
use gpui::{TestAppContext, VisualTestContext};

use crate::store::offer;
use crate::test_support::{
    click, open_workspace, press_as_agent, rig, settle_view, silent_text, unreachable_controls,
};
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

#[gpui::test]
fn text_drawn_without_a_readable_name_is_reported(cx: &mut TestAppContext) {
    struct Quiet;
    impl gpui::Render for Quiet {
        fn render(
            &mut self,
            _: &mut gpui::Window,
            _: &mut gpui::Context<Self>,
        ) -> impl gpui::IntoElement {
            use gpui::ParentElement as _;
            gpui::div()
                .child("Drawn only")
                .child(crate::ui::said("Drawn and readable"))
        }
    }
    let _rig = rig(cx);
    let window = cx.add_window(|_, _| Quiet);
    let mut cx = VisualTestContext::from_window(window.into(), cx);
    assert_eq!(silent_text(&mut cx), ["Drawn only"]);
}

#[gpui::test]
fn a_row_says_its_cover_and_its_place_in_the_list(cx: &mut TestAppContext) {
    let (_rig, mut cx) = with_books(&["First", "Second"], cx);
    let tree = Tree::read(&mut cx);
    for (place, name) in [((1, 2), "First"), ((2, 2), "Second")] {
        let row = tree.find("ListBoxOption", name).expect("the book's row");
        assert_eq!(row.place, Some(place));
        assert!(tree
            .find("Image", &format!("No cover art for {name}"))
            .is_some());
    }
    let list = tree.find("ListBox", "Titles").expect("the list");
    assert!(list.value.starts_with("2 titles"), "{}", list.value);
}

#[gpui::test]
fn an_open_panel_is_named_and_its_button_says_it_is_open(cx: &mut TestAppContext) {
    let (rig, mut cx) = with_books(&["First"], cx);
    for (trigger, button, role, panel) in [
        ("audio-badge", "Audio settings for First", "Group", None),
        (
            "naming-preset-info",
            "About naming presets",
            "Group",
            Some("About naming presets"),
        ),
    ] {
        let expanded = |cx: &mut VisualTestContext| {
            let tree = Tree::read(cx);
            tree.find("Button", button).expect("the button").expanded
        };
        assert_eq!(expanded(&mut cx), Some(false), "{button}");
        click(&rig, &mut cx, trigger);
        assert_eq!(expanded(&mut cx), Some(true), "{button}");
        let mut panels = names(&Tree::read(&mut cx), role);
        panels.retain(|name| name != "AudioBook Boss");
        assert_eq!(panels.len(), 1, "{panels:?}");
        assert!(panel.is_none_or(|name| panels[0] == name), "{panels:?}");
        cx.simulate_keystrokes("escape");
        settle_view(&rig, &mut cx);
    }
}

#[gpui::test]
fn an_open_menu_is_a_named_list(cx: &mut TestAppContext) {
    let (rig, mut cx) = with_books(&[], cx);
    click(&rig, &mut cx, "dropdown-concurrency");
    let tree = Tree::read(&mut cx);
    let menu = names(&tree, "ComboBox");
    let lists = names(&tree, "ListBox");
    assert!(
        lists.iter().any(|list| menu.contains(list)),
        "{lists:?} in {menu:?}"
    );
}

#[gpui::test]
fn the_same_offer_on_two_books_names_each_book(cx: &mut TestAppContext) {
    let (rig, mut cx) = with_books(&["First", "Second"], cx);
    let mut output = cx.read(|cx| (*rig.link.parts.output.read(cx).value).clone());
    output.revision += 1;
    output.restart_offers = cx.read(|cx| {
        let titles = &rig.link.parts.titles.read(cx).value.titles;
        let offered = titles.iter().map(|title| RestartOffer {
            title_id: title.anchor.input_id.clone(),
            operation_id: OperationId("op-1".into()),
            revision: 1,
            from: "/out/Old.m4b".into(),
            to: "/out/New.m4b".into(),
        });
        offered.collect()
    });
    cx.update(|_, cx| offer(&rig.link.parts.output, output, cx));
    settle_view(&rig, &mut cx);
    let tree = Tree::read(&mut cx);
    for name in ["First", "Second"] {
        for button in ["Restart", "Keep Location for"] {
            let name = format!("{button} {name}");
            assert!(tree.find("Button", &name).is_some(), "{name}");
        }
    }
}

fn titles(rig: &Rig) -> Vec<String> {
    let snapshot = rig.link.bridge.session_snapshot();
    let titles = snapshot.titles.expect("the titles").titles;
    titles.into_iter().map(|title| title.anchor.label).collect()
}

#[gpui::test]
fn pressing_a_control_scrolled_out_of_sight_presses_that_control(cx: &mut TestAppContext) {
    let names: Vec<String> = (1..=12).map(|book| format!("Book {book:02}")).collect();
    let names: Vec<&str> = names.iter().map(String::as_str).collect();
    let (rig, mut cx) = with_books(&names, cx);
    cx.simulate_resize(gpui::size(gpui::px(1100.0), gpui::px(700.0)));
    settle_view(&rig, &mut cx);
    let order = || titles(&rig);
    assert_eq!(order()[1], "Book 02");
    let first = cx.debug_bounds("title-row-0").expect("the first row");
    cx.simulate_event(gpui::ScrollEvent {
        position: first.center(),
        delta: gpui::ScrollDelta::Pixels(gpui::point(gpui::px(0.0), gpui::px(-210.0))),
        ..Default::default()
    });
    cx.run_until_parked();
    let hidden = cx.debug_bounds("move-down-1").expect("a drawn row");
    assert!(
        hidden.center().y < first.top(),
        "{hidden:?} is still in the list"
    );
    press_as_agent(&mut cx, "move-down-1");
    settle_view(&rig, &mut cx);
    assert_eq!(
        order()[1..3],
        ["Book 03".to_string(), "Book 02".to_string()]
    );
}

#[gpui::test]
fn a_control_behind_an_open_dialog_cannot_be_pressed(cx: &mut TestAppContext) {
    let (rig, mut cx) = with_books(&["First", "Second"], cx);
    click(&rig, &mut cx, "open-settings");
    press_as_agent(&mut cx, "remove-0");
    settle_view(&rig, &mut cx);
    assert_eq!(titles(&rig), ["First", "Second"]);
}
