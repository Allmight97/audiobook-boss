use abb_engine::audio::AudioIntent;
use abb_engine::output_artifact::NamingPreset;
use abb_engine::session::{MetadataField, SessionIntent};
use gpui::{Entity, Focusable, TestAppContext, VisualTestContext};

use super::tags::{all_tag_rows, summary_tag_rows};
use super::OutputAndTagsPanel;
use crate::test_support::{click, rig, Rig};

fn open_panel(
    rig: &Rig,
    cx: &mut TestAppContext,
) -> (Entity<OutputAndTagsPanel>, VisualTestContext) {
    let link = rig.link.clone();
    let window = cx.add_window(|window, cx| OutputAndTagsPanel::new(link, window, cx));
    let view = window.root(cx).expect("output panel");
    let cx = VisualTestContext::from_window(window.into(), cx);
    cx.run_until_parked();
    (view, cx)
}

#[gpui::test]
async fn custom_template_editing_dispatches_to_the_engine(cx: &mut TestAppContext) {
    let rig = rig(cx);
    let (view, mut cx) = open_panel(&rig, cx);

    let set_preset = cx.update(|_, cx| {
        rig.link.dispatch_session(
            SessionIntent::SetNamingPreset {
                preset: NamingPreset::CustomTemplate,
            },
            cx,
        )
    });
    set_preset.await;
    rig.settle();
    cx.update(|_, cx| rig.link.drain_events(cx));
    cx.run_until_parked();
    assert!(cx.debug_bounds("custom-template-row").is_some());

    cx.update(|window, cx| {
        let state = view.read(cx).template_field().state().clone();
        state.read(cx).focus_handle(cx).focus(window, cx);
    });
    cx.simulate_input("{author}/{series}/{title}");
    cx.run_until_parked();
    rig.settle();
    cx.update(|_, cx| rig.link.drain_events(cx));
    cx.run_until_parked();

    assert_eq!(
        cx.read(|cx| rig.link.parts.output.read(cx).value.template.clone()),
        "{author}/{series}/{title}"
    );
}

#[gpui::test]
async fn title_and_author_edits_reach_the_tag_preview_and_the_encoder_editor_sets_the_intent(
    cx: &mut TestAppContext,
) {
    let rig = rig(cx);
    let book = rig.wav("book");
    let imported = rig.import(&[book]);
    cx.update(|cx| rig.link.apply_reply(imported, cx));

    let (_view, mut cx) = open_panel(&rig, cx);
    let binding = cx.read(|cx| rig.link.parts.metadata.read(cx).value.binding);
    let edits = cx.update(|_, cx| {
        (
            rig.link.dispatch_session(
                SessionIntent::SetField {
                    binding,
                    field: MetadataField::Title,
                    value: "Dune".into(),
                },
                cx,
            ),
            rig.link.dispatch_session(
                SessionIntent::SetField {
                    binding,
                    field: MetadataField::Author,
                    value: "Frank Herbert".into(),
                },
                cx,
            ),
        )
    });
    edits.0.await;
    edits.1.await;
    rig.settle();
    cx.update(|_, cx| rig.link.drain_events(cx));
    cx.run_until_parked();

    let tags = cx.read(|cx| rig.link.parts.metadata.read(cx).value.tags.clone());
    let all = all_tag_rows(&tags);
    assert_eq!(all[0], ("Title (Book Title)", "Dune"));
    assert_eq!(all[2], ("Artist (Author)", "Frank Herbert"));
    let summary = summary_tag_rows(&tags);
    assert_eq!(summary[0], ("Title", "Dune"));
    assert_eq!(summary[1], ("Author", "Frank Herbert"));
    assert!(cx.debug_bounds("dropdown-enc-format").is_none());
    click(&rig, &mut cx, "encoder-toggle");
    assert!(cx.debug_bounds("dropdown-enc-format").is_some());
    click(&rig, &mut cx, "dropdown-enc-intent");
    click(&rig, &mut cx, "dropdown-enc-intent-option-1");
    assert_eq!(
        cx.read(|cx| rig.link.parts.audio.read(cx).value.defaults.choice.intent),
        AudioIntent::Preserve
    );
}
