use abb_engine::session::CoverEdit;
use abb_engine::session::{MetadataField, SelectionModifiers, SessionIntent};
use gpui::{AppContext, Entity, EntityInputHandler, Focusable, TestAppContext, VisualTestContext};

use super::MetadataPanel;
use crate::test_support::rig;
use crate::ui::cover_cache::CoverCache;

fn select(rig: &crate::test_support::Rig, cx: &mut TestAppContext, index: usize) {
    let title_id = cx.read(|cx| {
        rig.link.parts.titles.read(cx).value.titles[index]
            .anchor
            .input_id
            .clone()
    });
    let reply = rig.reply(SessionIntent::SelectFile {
        title_id,
        modifiers: SelectionModifiers::default(),
    });
    cx.update(|cx| rig.link.apply_reply(reply, cx));
}

fn open(
    rig: &crate::test_support::Rig,
    cx: &mut TestAppContext,
) -> (Entity<MetadataPanel>, VisualTestContext) {
    cx.update(gpui_base::init);
    let link = rig.link.clone();
    let window = cx.add_window(move |window, cx| {
        let covers = cx.new(|_| CoverCache::new(link.clone()));
        MetadataPanel::new(link, covers, window, cx)
    });
    let panel = window.root(cx).expect("metadata panel");
    let visual = VisualTestContext::from_window(window.into(), cx);
    visual.run_until_parked();
    (panel, visual)
}

#[gpui::test]
fn editing_a_field_dispatches_against_the_current_binding(cx: &mut TestAppContext) {
    let rig = rig(cx);
    let first = rig.wav("first");
    let second = rig.wav("second");
    rig.import(&[first, second]);
    rig.drain(cx);
    select(&rig, cx, 0);
    let (panel, mut visual) = open(&rig, cx);
    let state = cx.read(|cx| {
        panel
            .read(cx)
            .fields
            .iter()
            .find(|(field, _)| *field == MetadataField::Genre)
            .expect("genre field")
            .1
            .state()
            .clone()
    });
    visual.update(|window, cx| state.read(cx).focus_handle(cx).focus(window, cx));
    visual.simulate_input("Fantasy");
    visual.run_until_parked();
    rig.drain(cx);
    assert_eq!(
        cx.read(|cx| {
            rig.link
                .parts
                .metadata
                .read(cx)
                .value
                .form
                .fields
                .iter()
                .find(|field| field.field == MetadataField::Genre)
                .expect("genre snapshot")
                .value
                .clone()
        }),
        "Fantasy"
    );
    select(&rig, cx, 1);
    visual.run_until_parked();
    assert_eq!(
        cx.read(|cx| {
            panel
                .read(cx)
                .fields
                .iter()
                .find(|(field, _)| *field == MetadataField::Genre)
                .expect("genre field")
                .1
                .value(cx)
                .to_string()
        }),
        ""
    );
}

#[gpui::test]
fn a_cover_file_load_and_clear_update_the_metadata_snapshot(cx: &mut TestAppContext) {
    let rig = rig(cx);
    let audio = rig.wav("cover-source");
    rig.import(&[audio]);
    rig.drain(cx);
    select(&rig, cx, 0);
    let (_panel, mut visual) = open(&rig, cx);
    let path = rig.file("cover.jpg", &abb_test_fixtures::media::minimal_jpg_bytes());
    let loaded = rig.reply(SessionIntent::EditCover {
        binding: rig.binding(),
        edit: CoverEdit::File(path.to_string_lossy().into_owned()),
    });
    cx.update(|cx| rig.link.apply_reply(loaded, cx));
    visual.run_until_parked();
    assert!(cx.read(|cx| rig.link.parts.metadata.read(cx).value.cover.image.is_some()));

    let clear = visual
        .debug_bounds("cover-clear")
        .expect("cover clear button");
    visual.simulate_click(clear.center(), gpui::Modifiers::none());
    visual.run_until_parked();
    assert!(cx.read(|cx| rig.link.parts.metadata.read(cx).value.cover.image.is_none()));
}

#[gpui::test]
fn a_keystroke_before_render_uses_the_displayed_binding_not_the_new_one(cx: &mut TestAppContext) {
    let rig = rig(cx);
    let (first, second) = (rig.wav("first"), rig.wav("second"));
    rig.import(&[first, second]);
    rig.drain(cx);
    select(&rig, cx, 0);
    let (panel, mut visual) = open(&rig, cx);

    visual.update(|window, cx| {
        let handle = panel.read(cx).fields[0].1.state().read(cx).focus_handle(cx);
        handle.focus(window, cx);
    });
    let before = visual.read(|cx| rig.link.parts.metadata.read(cx).value.binding);
    let second_id = visual.read(|cx| {
        rig.link.parts.titles.read(cx).value.titles[1]
            .anchor
            .input_id
            .clone()
    });
    let reply = rig.reply(SessionIntent::SelectFile {
        title_id: second_id,
        modifiers: SelectionModifiers::default(),
    });
    visual.update(|window, cx| {
        rig.link.apply_reply(reply, cx);
        let after = rig.link.parts.metadata.read(cx).value.binding;
        assert_ne!(before, after);
        assert_eq!(panel.read(cx).displayed_binding.get(), before);
        let state = panel.read(cx).fields[0].1.state().clone();
        state.update(cx, |state, cx| {
            state.replace_text_in_range(None, "!", window, cx);
        });
    });
    visual.run_until_parked();
    let second_title = visual.read(|cx| {
        rig.link.parts.metadata.read(cx).value.form.fields[0]
            .value
            .clone()
    });
    assert_eq!(second_title, "second");
}

#[gpui::test]
fn pending_cover_picker_cannot_edit_another_title(cx: &mut TestAppContext) {
    let rig = rig(cx);
    rig.import(&[rig.wav("first"), rig.wav("second")]);
    rig.drain(cx);
    select(&rig, cx, 0);
    let (panel, mut visual) = open(&rig, cx);
    panel.update(cx, |panel, cx| panel.pick_cover(cx));
    visual.run_until_parked();
    select(&rig, cx, 1);
    let path = rig.file("cover.jpg", &abb_test_fixtures::media::minimal_jpg_bytes());
    cx.simulate_path_prompt_response(|_| Some(vec![path]));
    crate::test_support::settle_view(&rig, &mut visual);
    assert!(!cx.read(|cx| rig.link.parts.metadata.read(cx).value.cover.custom));
    assert!(cx.read(|cx| rig.link.notices.read(cx).refusal.is_some()));
}
