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
fn one_file_shows_its_own_properties_and_two_share_only_their_codec(cx: &mut TestAppContext) {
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
    assert!(view.sample_rate.ends_with(" Hz"), "{}", view.sample_rate);
    assert_eq!(view.channels, "1 ch");
    assert!(view.bitrate.ends_with(" kbps"), "{}", view.bitrate);
    assert_eq!(view.codec, "PCM S16LE");
    assert!(view.file_size.ends_with(" KB"), "{}", view.file_size);
    assert_eq!(view.companions, "None");
    assert!(
        view.combined_size.ends_with(" KB"),
        "{}",
        view.combined_size
    );

    select(&rig, cx, 0, true);
    let view = inspect(&rig, cx);
    assert_eq!(view.context, InspectorContext::Multi { count: 2 });
    assert_eq!(view.bitrate, "---");
    assert_eq!(view.codec, "PCM S16LE");
    assert_eq!(view.companions, "None");
}
