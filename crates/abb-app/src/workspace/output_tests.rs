use abb_engine::audio::{AudioIntent, AudiobookFormat, ChannelConfig};
use abb_engine::output_artifact::NamingPreset;
use abb_engine::session::{AudioEdit, MetadataField, SessionIntent};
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
async fn encoder_edits_and_all_twelve_tag_preview_rows_reflect_engine_state(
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
            rig.link.dispatch_session(
                SessionIntent::SetDefaultAudio {
                    edit: AudioEdit::Intent(AudioIntent::Encode),
                },
                cx,
            ),
            rig.link.dispatch_session(
                SessionIntent::SetDefaultAudio {
                    edit: AudioEdit::Format(AudiobookFormat::M4b),
                },
                cx,
            ),
            rig.link.dispatch_session(
                SessionIntent::SetDefaultAudio {
                    edit: AudioEdit::Channels(ChannelConfig::Mono),
                },
                cx,
            ),
        )
    });
    edits.0.await;
    edits.1.await;
    edits.2.await;
    edits.3.await;
    edits.4.await;
    rig.settle();
    cx.update(|_, cx| rig.link.drain_events(cx));
    cx.run_until_parked();

    assert!(cx.debug_bounds("encoder-settings-panel").is_some());
    assert!(cx.debug_bounds("tags-preview").is_some());
    let tags = cx.read(|cx| rig.link.parts.metadata.read(cx).value.tags.clone());
    let all = all_tag_rows(&tags);
    assert_eq!(all[0], ("Title (Book Title)", "Dune"));
    assert_eq!(all[2], ("Artist (Author)", "Frank Herbert"));
    assert_eq!(all[11].0, "TCON (Genre)");
    let summary = summary_tag_rows(&tags);
    assert_eq!(summary[0], ("Title", "Dune"));
    assert_eq!(summary[1], ("Author", "Frank Herbert"));
    assert!(cx.debug_bounds("encoder-toggle").is_some());
    assert!(cx.debug_bounds("dropdown-enc-format").is_none());
    click(&rig, &mut cx, "encoder-toggle");
    assert!(cx.debug_bounds("dropdown-enc-format").is_some());
    assert_eq!(
        cx.read(|cx| rig.link.parts.audio.read(cx).value.defaults.choice.channels),
        ChannelConfig::Mono
    );
    click(&rig, &mut cx, "dropdown-enc-intent");
    click(&rig, &mut cx, "dropdown-enc-intent-option-1");
    assert_eq!(
        cx.read(|cx| rig.link.parts.audio.read(cx).value.defaults.choice.intent),
        AudioIntent::Preserve
    );

    assert!(cx.debug_bounds("naming-preset-info-popover").is_none());
    click(&rig, &mut cx, "naming-preset-info");
    assert!(cx.debug_bounds("naming-preset-info-popover").is_some());
}
