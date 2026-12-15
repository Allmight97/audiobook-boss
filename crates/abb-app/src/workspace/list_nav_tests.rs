use abb_engine::session::SelectionSnapshot;
use gpui::{TestAppContext, VisualTestContext};

use super::{target_index, NavTarget};
use crate::test_support::{click, open_workspace, rig, settle_view, shows, Rig};

fn selected(rig: &Rig, cx: &VisualTestContext) -> Vec<usize> {
    cx.read(|cx| {
        rig.link
            .parts
            .selection
            .read(cx)
            .value
            .selected_indices
            .clone()
    })
}

fn labels(rig: &Rig, cx: &VisualTestContext) -> Vec<String> {
    cx.read(|cx| {
        rig.link
            .parts
            .titles
            .read(cx)
            .value
            .titles
            .iter()
            .map(|title| title.anchor.label.clone())
            .collect()
    })
}

#[test]
fn target_index_handles_empty_unselected_and_bounds() {
    let empty = SelectionSnapshot {
        revision: 0,
        selected_indices: Vec::new(),
        selected_anchor: None,
        selected_lead: None,
        can_group: false,
    };
    assert_eq!(target_index(0, &empty, NavTarget::Next), None);
    assert_eq!(target_index(3, &empty, NavTarget::Next), Some(0));
    assert_eq!(target_index(3, &empty, NavTarget::Prev), Some(2));
    assert_eq!(target_index(3, &empty, NavTarget::First), Some(0));
    assert_eq!(target_index(3, &empty, NavTarget::Last), Some(2));

    let middle = SelectionSnapshot {
        revision: 1,
        selected_indices: vec![1],
        selected_anchor: Some(1),
        selected_lead: Some(1),
        can_group: false,
    };
    assert_eq!(target_index(3, &middle, NavTarget::Next), Some(2));
    assert_eq!(target_index(3, &middle, NavTarget::Prev), Some(0));

    let end = SelectionSnapshot {
        revision: 2,
        selected_indices: vec![2],
        selected_anchor: Some(2),
        selected_lead: Some(2),
        can_group: false,
    };
    assert_eq!(target_index(3, &end, NavTarget::Next), Some(2));
}

#[gpui::test]
fn keyboard_navigation_selects_extends_clears_and_removes_titles(cx: &mut TestAppContext) {
    let rig = rig(cx);
    let paths = [rig.wav("alpha"), rig.wav("beta"), rig.wav("gamma")];
    let (_view, mut cx) = open_workspace(&rig, cx);
    let reply = rig.import(&paths);
    cx.update(|_, cx| rig.link.apply_reply(reply, cx));
    assert!(shows(&mut cx, "title-row"));

    click(&rig, &mut cx, "title-row-0");
    assert_eq!(selected(&rig, &cx), vec![0]);

    cx.simulate_keystrokes("shift-down");
    settle_view(&rig, &mut cx);
    assert_eq!(selected(&rig, &cx), vec![0, 1]);

    cx.simulate_keystrokes("shift-down");
    settle_view(&rig, &mut cx);
    assert_eq!(selected(&rig, &cx), vec![0, 1, 2]);

    cx.simulate_keystrokes("end");
    settle_view(&rig, &mut cx);
    assert_eq!(selected(&rig, &cx), vec![2]);

    cx.simulate_keystrokes("shift-up");
    settle_view(&rig, &mut cx);
    assert_eq!(selected(&rig, &cx), vec![1, 2]);

    cx.simulate_keystrokes("shift-up");
    settle_view(&rig, &mut cx);
    assert_eq!(selected(&rig, &cx), vec![0, 1, 2]);

    cx.simulate_keystrokes("home");
    settle_view(&rig, &mut cx);
    assert_eq!(selected(&rig, &cx), vec![0]);

    cx.simulate_keystrokes("down");
    settle_view(&rig, &mut cx);
    assert_eq!(selected(&rig, &cx), vec![1]);

    cx.simulate_keystrokes("backspace");
    settle_view(&rig, &mut cx);
    assert_eq!(labels(&rig, &cx), vec!["alpha", "gamma"]);

    click(&rig, &mut cx, "title-row-0");
    assert_eq!(selected(&rig, &cx), vec![0]);
    cx.simulate_keystrokes("escape");
    settle_view(&rig, &mut cx);
    assert!(selected(&rig, &cx).is_empty());
}

#[gpui::test]
fn drag_reorder_helpers_reorder_titles_and_grouped_sources(cx: &mut TestAppContext) {
    let rig = rig(cx);
    let paths = [rig.wav("alpha"), rig.wav("beta"), rig.wav("gamma")];
    let (view, mut cx) = open_workspace(&rig, cx);
    let reply = rig.import(&paths);
    cx.update(|_, cx| rig.link.apply_reply(reply, cx));
    assert!(shows(&mut cx, "title-row"));

    let gamma_id = cx.read(|cx| {
        rig.link.parts.titles.read(cx).value.titles[2]
            .anchor
            .input_id
            .clone()
    });
    cx.update(|_, cx| {
        view.update(cx, |view, cx| view.reorder_title(gamma_id, 0, cx));
    });
    settle_view(&rig, &mut cx);
    assert_eq!(labels(&rig, &cx), vec!["gamma", "alpha", "beta"]);

    click(&rig, &mut cx, "title-row-0");
    cx.simulate_keystrokes("shift-down");
    settle_view(&rig, &mut cx);
    click(&rig, &mut cx, "group-enabled");
    let grouped_id = cx.read(|cx| {
        rig.link.parts.titles.read(cx).value.titles[0]
            .anchor
            .input_id
            .clone()
    });
    let before: Vec<String> = cx.read(|cx| {
        rig.link.parts.titles.read(cx).value.titles[0]
            .sources
            .iter()
            .map(|src| src.file.label.clone())
            .collect()
    });
    cx.update(|_, cx| {
        view.update(cx, |view, cx| view.reorder_source(grouped_id, 0, 1, cx));
    });
    settle_view(&rig, &mut cx);
    let after: Vec<String> = cx.read(|cx| {
        rig.link.parts.titles.read(cx).value.titles[0]
            .sources
            .iter()
            .map(|src| src.file.label.clone())
            .collect()
    });
    assert_eq!(after, vec![before[1].clone(), before[0].clone()]);
}

#[gpui::test]
fn removal_requires_one_confirmation_for_all_edited_titles(cx: &mut TestAppContext) {
    use abb_engine::session::{MetadataField, SessionIntent};
    let rig = rig(cx);
    let (_, mut cx) = open_workspace(&rig, cx);
    let reply = rig.import(&[rig.wav("alpha"), rig.wav("beta")]);
    cx.update(|_, cx| rig.link.apply_reply(reply, cx));
    click(&rig, &mut cx, "title-row-0");
    cx.simulate_keystrokes("shift-down");
    settle_view(&rig, &mut cx);
    let reply = rig.reply(SessionIntent::SetField {
        binding: rig.binding(),
        field: MetadataField::Genre,
        value: "Mystery".into(),
    });
    cx.update(|_, cx| rig.link.apply_reply(reply, cx));
    cx.simulate_keystrokes("backspace");
    settle_view(&rig, &mut cx);
    assert_eq!(labels(&rig, &cx).len(), 2);
    assert_eq!(
        cx.pending_prompt().expect("confirm").0,
        "Remove 2 titles with unsaved edits?"
    );
    cx.simulate_prompt_answer("Cancel");
    settle_view(&rig, &mut cx);
    assert_eq!(labels(&rig, &cx).len(), 2);
    assert!(cx.read(|cx| rig.link.parts.metadata.read(cx).value.has_pending_edits));
    click(&rig, &mut cx, "clear-all");
    cx.simulate_prompt_answer("Remove");
    settle_view(&rig, &mut cx);
    assert!(labels(&rig, &cx).is_empty());
}

#[gpui::test]
fn page_keys_move_ten_titles(cx: &mut TestAppContext) {
    let rig = rig(cx);
    let (_, mut cx) = open_workspace(&rig, cx);
    let paths = (0..12)
        .map(|i| rig.wav(&format!("chapter-{i}")))
        .collect::<Vec<_>>();
    let reply = rig.import(&paths);
    cx.update(|_, cx| rig.link.apply_reply(reply, cx));
    click(&rig, &mut cx, "title-row-0");
    cx.simulate_keystrokes("pagedown");
    settle_view(&rig, &mut cx);
    assert_eq!(selected(&rig, &cx), vec![10]);
    cx.simulate_keystrokes("pageup");
    settle_view(&rig, &mut cx);
    assert_eq!(selected(&rig, &cx), vec![0]);
}

#[gpui::test]
fn clear_all_distinguishes_titles_removed_from_titles_with_edits(cx: &mut TestAppContext) {
    use abb_engine::session::{MetadataField, SessionIntent};
    let rig = rig(cx);
    let (_, mut cx) = open_workspace(&rig, cx);
    let reply = rig.import(&[rig.wav("alpha"), rig.wav("beta")]);
    cx.update(|_, cx| rig.link.apply_reply(reply, cx));
    click(&rig, &mut cx, "title-row-0");
    let reply = rig.reply(SessionIntent::SetField {
        binding: rig.binding(),
        field: MetadataField::Genre,
        value: "Mystery".into(),
    });
    cx.update(|_, cx| rig.link.apply_reply(reply, cx));
    click(&rig, &mut cx, "clear-all");
    let (question, detail) = cx.pending_prompt().expect("confirm");
    assert_eq!(question, "Remove 2 titles?");
    assert!(detail.contains("1 title has unsaved edits"), "{detail}");
    cx.simulate_prompt_answer("Cancel");
    settle_view(&rig, &mut cx);
    assert_eq!(labels(&rig, &cx).len(), 2);
}
