use abb_engine::session::{SelectionModifiers, SessionIntent};
use gpui::TestAppContext;

use super::{inspector_view, InspectorContext, InspectorView};
use crate::test_support::{rig, Rig};

fn inspect(rig: &Rig, cx: &TestAppContext) -> InspectorView {
    cx.read(|cx| {
        inspector_view(
            &rig.link.parts.titles.read(cx).value,
            &rig.link.parts.selection.read(cx).value,
        )
    })
}

fn select(rig: &Rig, cx: &mut TestAppContext, index: usize, multi: bool) {
    let title_id = cx.read(|cx| {
        rig.link.parts.titles.read(cx).value.titles[index]
            .anchor
            .input_id
            .clone()
    });
    let modifiers = SelectionModifiers {
        multi,
        range: false,
    };
    let reply = rig.reply(SessionIntent::SelectFile {
        title_id,
        modifiers,
    });
    cx.update(|cx| rig.link.apply_reply(reply, cx));
}

#[gpui::test]
fn nothing_selected_shows_dashes_and_no_combined_size(cx: &mut TestAppContext) {
    let rig = rig(cx);
    let view = inspect(&rig, cx);
    assert_eq!(view.context, InspectorContext::Empty);
    let values: Vec<&str> = view.properties().iter().map(|(_, value)| *value).collect();
    assert_eq!(
        values,
        ["---", "---", "---", "---", "---", "---", "---", "--- MB"]
    );
}

#[gpui::test]
fn one_selected_file_shows_its_eight_properties(cx: &mut TestAppContext) {
    let rig = rig(cx);
    let (first, second) = (rig.wav("alpha"), rig.wav("beta"));
    let imported = rig.import(&[first, second]);
    cx.update(|cx| rig.link.apply_reply(imported, cx));
    select(&rig, cx, 1, false);

    let view = inspect(&rig, cx);
    assert_eq!(
        view.context,
        InspectorContext::Single {
            name: "beta.wav".into(),
            position: "2 of 2".into(),
        }
    );
    let labels: Vec<&str> = view.properties().iter().map(|(label, _)| *label).collect();
    assert_eq!(
        labels,
        [
            "Bitrate:",
            "Sample Rate:",
            "Channels:",
            "Codec:",
            "Decoder:",
            "File Size:",
            "Supplemental:",
            "Combined Size:"
        ]
    );
    assert!(view.sample_rate.ends_with(" Hz"), "{}", view.sample_rate);
    assert_eq!(view.channels, "1 ch");
    assert!(view.bitrate.ends_with(" kbps"), "{}", view.bitrate);
    assert_ne!(view.codec, "---");
    assert_ne!(view.decoder, "---");
    assert!(view.file_size.ends_with(" KB"), "{}", view.file_size);
    assert_eq!(view.companions, "None");
    assert!(
        view.combined_size.ends_with(" KB"),
        "{}",
        view.combined_size
    );
}

#[gpui::test]
fn several_selected_files_share_only_their_common_codec(cx: &mut TestAppContext) {
    let rig = rig(cx);
    let (first, second) = (rig.wav("alpha"), rig.wav("beta"));
    let imported = rig.import(&[first, second]);
    cx.update(|cx| rig.link.apply_reply(imported, cx));
    select(&rig, cx, 0, false);
    select(&rig, cx, 1, true);

    let view = inspect(&rig, cx);
    assert_eq!(view.context, InspectorContext::Multi { count: 2 });
    assert_eq!(view.bitrate, "---");
    assert_ne!(view.codec, "Mixed");
    assert_eq!(view.companions, "None");
}
