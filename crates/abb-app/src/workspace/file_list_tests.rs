use abb_engine::audio::AudioIntent;
use abb_engine::session::SortDirection;
use gpui::{px, Modifiers, TestAppContext, VisualTestContext};

use crate::test_support::{
    click, click_with, open_workspace, press, primary, rig, settle_view, shows, Rig,
};
use crate::workspace::inspector::{inspector_view, InspectorContext};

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

fn context(rig: &Rig, cx: &VisualTestContext) -> InspectorContext {
    cx.read(|cx| {
        inspector_view(
            &rig.link.parts.titles.read(cx).value,
            &rig.link.parts.selection.read(cx).value,
        )
        .context
    })
}

fn imported(names: &[&str], cx: &mut TestAppContext) -> (Rig, VisualTestContext) {
    let rig = rig(cx);
    let paths: Vec<_> = names.iter().map(|name| rig.wav(name)).collect();
    let (_view, mut cx) = open_workspace(&rig, cx);
    let reply = rig.import(&paths);
    cx.update(|_, cx| rig.link.apply_reply(reply, cx));
    assert!(shows(&mut cx, "title-row"));
    (rig, cx)
}

fn command() -> Modifiers {
    Modifiers {
        platform: true,
        ..Modifiers::default()
    }
}

#[gpui::test]
fn clicks_select_titles_and_the_inspector_follows(cx: &mut TestAppContext) {
    let (rig, mut cx) = imported(&["alpha", "beta"], cx);
    assert!(shows(&mut cx, "cover-fallback"));

    click(&rig, &mut cx, "title-row-1");
    assert_eq!(selected(&rig, &cx), vec![1]);
    assert_eq!(
        context(&rig, &cx),
        InspectorContext::Single {
            name: "beta.wav".into(),
            position: "2 of 2".into()
        }
    );

    click_with(&rig, &mut cx, "title-row-0", command());
    assert_eq!(selected(&rig, &cx), vec![0, 1]);
    assert_eq!(context(&rig, &cx), InspectorContext::Multi { count: 2 });
    assert!(shows(&mut cx, "group-enabled"));
    assert!(shows(&mut cx, "selection-audio"));
}

#[gpui::test]
fn select_all_in_the_list_then_group_and_ungroup(cx: &mut TestAppContext) {
    let (rig, mut cx) = imported(&["alpha", "beta"], cx);
    click(&rig, &mut cx, "title-row-0");
    cx.simulate_keystrokes(&primary("a"));
    crate::test_support::settle_view(&rig, &mut cx);
    assert_eq!(selected(&rig, &cx), vec![0, 1]);

    click(&rig, &mut cx, "group-enabled");
    let titles = cx.read(|cx| rig.link.parts.titles.read(cx).value.titles.clone());
    assert_eq!(titles.len(), 1);
    assert_eq!(titles[0].sources.len(), 2);

    assert!(!shows(&mut cx, "title-source"));
    click(&rig, &mut cx, "sources-toggle-0");
    assert!(shows(&mut cx, "title-source"));
    click(&rig, &mut cx, "source-down-0");
    let order = cx.read(|cx| {
        rig.link.parts.titles.read(cx).value.titles[0]
            .sources
            .iter()
            .map(|source| source.file.label.clone())
            .collect::<Vec<_>>()
    });
    assert_eq!(order, ["beta", "alpha"]);

    click(&rig, &mut cx, "ungroup");
    assert_eq!(labels(&rig, &cx).len(), 2);
}

#[gpui::test]
fn move_sort_and_restore_reorder_the_list(cx: &mut TestAppContext) {
    let (rig, mut cx) = imported(&["alpha", "beta"], cx);
    let initial = labels(&rig, &cx);
    let mut reversed = initial.clone();
    reversed.reverse();
    assert!(!shows(&mut cx, "restore-order"));

    click(&rig, &mut cx, "move-down-0");
    assert_eq!(labels(&rig, &cx), reversed);
    click(&rig, &mut cx, "move-up-1");
    assert_eq!(labels(&rig, &cx), initial);

    click(&rig, &mut cx, "sort-ascending");
    assert_eq!(labels(&rig, &cx), ["alpha", "beta"]);
    click(&rig, &mut cx, "sort-descending");
    assert_eq!(labels(&rig, &cx), ["beta", "alpha"]);
    let direction = cx.read(|cx| rig.link.parts.titles.read(cx).value.sort_direction);
    assert_eq!(direction, SortDirection::Descending);

    let differs = |cx: &VisualTestContext| {
        cx.read(|cx| {
            rig.link
                .parts
                .titles
                .read(cx)
                .value
                .order_differs_from_import
        })
    };
    if differs(&cx) {
        click(&rig, &mut cx, "restore-order");
    }
    assert!(!differs(&cx));
    assert!(!shows(&mut cx, "restore-order"));

    assert_eq!(labels(&rig, &cx), initial);
    click(&rig, &mut cx, "remove-0");
    assert_eq!(labels(&rig, &cx).len(), 1);
    click(&rig, &mut cx, "clear-all");
    assert!(labels(&rig, &cx).is_empty());
    assert!(shows(&mut cx, "empty-list"));
}

#[gpui::test]
fn a_title_audio_override_reaches_the_engine(cx: &mut TestAppContext) {
    let (rig, mut cx) = imported(&["alpha"], cx);
    let id = cx.read(|cx| {
        rig.link.parts.titles.read(cx).value.titles[0]
            .anchor
            .input_id
            .clone()
    });
    assert!(shows(&mut cx, "drag-grip"));
    assert!(shows(&mut cx, "title-status-mark"));
    assert!(shows(&mut cx, "audio-badge"));
    click(&rig, &mut cx, "audio-badge");
    assert!(shows(&mut cx, "audio-panel"));

    let options = cx.read(|cx| {
        rig.link.parts.audio.read(cx).value.titles[&id]
            .facts
            .intent_options
            .clone()
    });
    let encode = options
        .iter()
        .position(|intent| *intent == AudioIntent::Encode)
        .expect("user preference is offered");
    click(&rig, &mut cx, "dropdown-audio-0-intent");
    let encode_opt: &'static str =
        Box::leak(format!("dropdown-audio-0-intent-option-{encode}").into_boxed_str());
    click(&rig, &mut cx, encode_opt);
    assert!(shows(&mut cx, "audio-encoding-toggle"));
    assert!(!shows(&mut cx, "dropdown-audio-0-encoder"));
    click(&rig, &mut cx, "audio-encoding-toggle");
    assert!(shows(&mut cx, "dropdown-audio-0-encoder"));
    assert!(shows(&mut cx, "audio-0-bitrate"));
    assert!(shows(&mut cx, "dropdown-audio-0-channels"));

    let preserve = options
        .iter()
        .position(|intent| *intent == AudioIntent::Preserve)
        .expect("keeping the original audio is offered");
    click(&rig, &mut cx, "dropdown-audio-0-intent");
    let option: &'static str =
        Box::leak(format!("dropdown-audio-0-intent-option-{preserve}").into_boxed_str());
    click(&rig, &mut cx, option);
    let intent = cx.read(|cx| {
        rig.link.parts.audio.read(cx).value.titles[&id]
            .request
            .intent
    });
    assert_eq!(intent, AudioIntent::Preserve);

    click(&rig, &mut cx, "audio-apply-defaults");
    let intent = cx.read(|cx| {
        rig.link.parts.audio.read(cx).value.titles[&id]
            .request
            .intent
    });
    assert_ne!(intent, AudioIntent::Preserve);
    click(&rig, &mut cx, "audio-panel-close");
    assert!(!shows(&mut cx, "audio-panel"));
}

#[gpui::test]
fn large_local_lists_virtualize_cover_requests_below_cache_cap(cx: &mut TestAppContext) {
    use crate::store::offer;
    use crate::ui::cover_cache::MAX_COVERS;
    use abb_engine::audio::AudioStatus;

    let rig = rig(cx);
    let seed = rig.wav("seed");
    let (view, mut cx) = open_workspace(&rig, cx);
    let reply = rig.import(&[seed]);
    cx.update(|_, cx| rig.link.apply_reply(reply, cx));

    let mut titles = cx.read(|cx| rig.link.parts.titles.read(cx).value.clone());
    let template = titles.titles[0].clone();
    let total = MAX_COVERS + 32;
    titles.titles = (0..total)
        .map(|index| {
            let mut item = template.clone();
            item.anchor.input_id = format!("title-{index}");
            item.anchor.label = format!("Book {index}");
            if let AudioStatus::Ready(ref mut probed) = item.anchor.status {
                probed.cover = Some(format!("local-cover-{index}"));
            }
            item
        })
        .collect();
    titles.revision += 1;
    cx.update(|_, cx| {
        offer(&rig.link.parts.titles, titles, cx);
    });
    cx.run_until_parked();
    let cached = cx.read(|cx| view.read(cx).covers.read(cx).len());
    assert!(
        cached < 100,
        "expected virtualized local list to request only visible covers, got {cached} of {total}"
    );
}

#[gpui::test]
fn title_rows_keep_one_line_text_at_the_app_line_height(cx: &mut TestAppContext) {
    let long = "An Extremely Long Audiobook Title That Needs Several Lines To Show In Full Inside The File List Column";
    let (_rig, mut cx) = imported(&[long], cx);

    let label = cx
        .debug_bounds("title-label-0")
        .expect("title label bounds");
    let details = cx
        .debug_bounds("title-details-0")
        .expect("title details bounds");

    assert!(
        label.size.height <= px(20.5),
        "a long title should truncate to one 16px line at 1.25 line height, got {:?}",
        label.size.height
    );
    assert!(
        details.size.height <= px(15.5),
        "the 12px details line should be one line at 1.25 line height, got {:?}",
        details.size.height
    );
}

fn tab_to_the_list(rig: &Rig, cx: &mut VisualTestContext) {
    let view = cx.update(|window, _| {
        window
            .root::<gpui_base::Root>()
            .flatten()
            .expect("the root")
    });
    let view: gpui::Entity<crate::workspace::WorkspaceView> = cx
        .read(|cx| view.read(cx).view().clone().downcast())
        .expect("the workspace");
    for _ in 0..60 {
        press(cx, "tab");
        settle_view(rig, cx);
        if cx.update(|window, cx| view.read(cx).list_focus.is_focused(window)) {
            return;
        }
    }
    panic!("Tab never reached the file list");
}

#[gpui::test]
fn tab_reaches_the_list_and_arrows_then_select_titles(cx: &mut TestAppContext) {
    let (rig, mut cx) = imported(&["alpha", "beta", "gamma"], cx);
    tab_to_the_list(&rig, &mut cx);
    press(&mut cx, "down");
    settle_view(&rig, &mut cx);
    assert_eq!(selected(&rig, &cx), vec![0]);
    press(&mut cx, "down");
    settle_view(&rig, &mut cx);
    assert_eq!(selected(&rig, &cx), vec![1]);
}

#[gpui::test]
fn a_moved_title_keeps_keyboard_focus_on_its_own_row_action(cx: &mut TestAppContext) {
    let (rig, mut cx) = imported(&["alpha", "beta", "gamma"], cx);
    tab_to_the_list(&rig, &mut cx);
    let mut moved = false;
    for _ in 0..12 {
        press(&mut cx, "tab");
        press(&mut cx, "space");
        settle_view(&rig, &mut cx);
        let now = labels(&rig, &cx);
        if now != ["alpha", "beta", "gamma"] {
            assert_eq!(
                now,
                ["beta", "alpha", "gamma"],
                "the first row action to change the list"
            );
            moved = true;
            break;
        }
        press(&mut cx, "escape");
        settle_view(&rig, &mut cx);
    }
    assert!(moved, "the keyboard never moved a title");
    press(&mut cx, "space");
    settle_view(&rig, &mut cx);
    assert_eq!(labels(&rig, &cx), ["beta", "gamma", "alpha"]);
}

#[cfg(unix)]
#[gpui::test]
fn invalid_native_path_never_imports_a_different_file(cx: &mut TestAppContext) {
    use std::os::unix::ffi::OsStrExt;
    let rig = rig(cx);
    let _twin = rig.wav("book-�");
    let bad = rig
        .folder
        .path()
        .join(std::ffi::OsStr::from_bytes(b"book-\xff.wav"));
    let (view, mut cx) = open_workspace(&rig, cx);
    cx.update(|_, cx| view.update(cx, |view, cx| view.import_paths(&[bad], cx)));
    settle_view(&rig, &mut cx);
    assert!(labels(&rig, &cx).is_empty());
    assert!(cx.read(|cx| rig.link.notices.read(cx).refusal.is_some()));
}

#[gpui::test]
fn escape_dismisses_audio_before_changing_selection(cx: &mut TestAppContext) {
    let (rig, mut cx) = imported(&["alpha"], cx);
    click(&rig, &mut cx, "title-row-0");
    click(&rig, &mut cx, "audio-badge");
    assert!(shows(&mut cx, "audio-panel"));
    cx.simulate_keystrokes("escape");
    settle_view(&rig, &mut cx);
    assert_eq!(selected(&rig, &cx), vec![0]);
    assert!(!shows(&mut cx, "audio-panel"));
}

#[gpui::test]
fn mixed_handling_requires_a_choice_before_conversion(cx: &mut TestAppContext) {
    use abb_engine::session::{AudioEdit, SessionIntent};
    let (rig, mut cx) = imported(&["alpha", "beta"], cx);
    for (index, intent) in [AudioIntent::Encode, AudioIntent::Preserve]
        .into_iter()
        .enumerate()
    {
        let id = cx.read(|cx| {
            rig.link.parts.titles.read(cx).value.titles[index]
                .anchor
                .input_id
                .clone()
        });
        let reply = rig.reply(SessionIntent::SetTitleAudio {
            title_ids: vec![id],
            edit: AudioEdit::Intent(intent),
        });
        cx.update(|_, cx| rig.link.apply_reply(reply, cx));
    }
    click(&rig, &mut cx, "title-row-0");
    cx.simulate_keystrokes("shift-down");
    settle_view(&rig, &mut cx);
    click(&rig, &mut cx, "selection-audio");
    assert!(shows(&mut cx, "selection-audio-panel"));
    assert!(!shows(&mut cx, "audio-encoding-toggle"));
    assert!(shows(&mut cx, "mixed-audio-handling"));
}

#[gpui::test]
fn invalid_retained_rate_can_be_replaced(cx: &mut TestAppContext) {
    use abb_engine::{
        audio::{EncoderType, FaacProfile, SampleRateConfig},
        session::{AudioEdit, SessionIntent},
    };
    let (rig, mut cx) = imported(&["alpha"], cx);
    for edit in [
        AudioEdit::Encoder(EncoderType::Faac),
        AudioEdit::SampleRate(SampleRateConfig::Explicit(22050)),
        AudioEdit::FaacProfile(FaacProfile::HeAacV1),
    ] {
        let reply = rig.reply(SessionIntent::SetDefaultAudio { edit });
        cx.update(|_, cx| rig.link.apply_reply(reply, cx));
    }
    click(&rig, &mut cx, "open-settings");
    assert!(shows(&mut cx, "dropdown-settings-audio-sample-rate"));
    let rate = cx
        .debug_bounds("dropdown-settings-audio-sample-rate")
        .expect("rate");
    let warning = cx.debug_bounds("sample-rate-warning").expect("warning");
    assert!(warning.top() >= rate.bottom());
    click(&rig, &mut cx, "dropdown-settings-audio-sample-rate");
    click(
        &rig,
        &mut cx,
        "dropdown-settings-audio-sample-rate-option-0",
    );
    assert_eq!(
        cx.read(|cx| rig
            .link
            .parts
            .audio
            .read(cx)
            .value
            .defaults
            .choice
            .sample_rate),
        SampleRateConfig::Auto
    );
}

#[gpui::test]
fn opus_bitrate_accepts_24_and_rejects_511(cx: &mut TestAppContext) {
    use abb_engine::{
        audio::AudiobookFormat,
        session::{AudioEdit, SessionIntent},
    };
    let (rig, mut cx) = imported(&["alpha"], cx);
    for edit in [
        AudioEdit::Format(AudiobookFormat::MkaOpus),
        AudioEdit::Intent(AudioIntent::Encode),
    ] {
        let reply = rig.reply(SessionIntent::SetDefaultAudio { edit });
        cx.update(|_, cx| rig.link.apply_reply(reply, cx));
    }
    click(&rig, &mut cx, "open-settings");
    for digits in ["2 4", "5 1 1"] {
        click(&rig, &mut cx, "settings-audio-bitrate");
        cx.simulate_keystrokes(&format!("{} {digits} enter", primary("a")));
        settle_view(&rig, &mut cx);
        assert_eq!(
            cx.read(|cx| rig
                .link
                .parts
                .audio
                .read(cx)
                .value
                .defaults
                .facts
                .bitrate_kbps),
            24
        );
    }
    assert!(cx.read(|cx| rig.link.notices.read(cx).refusal.is_some()));
}

fn title_bitrate(rig: &Rig, cx: &VisualTestContext) -> u16 {
    cx.read(|cx| {
        let title = &rig.link.parts.titles.read(cx).value.titles[0];
        rig.link.parts.audio.read(cx).value.titles[&title.anchor.input_id]
            .facts
            .bitrate_kbps
    })
}

fn type_title_bitrate(rig: &Rig, cx: &mut VisualTestContext, digits: &str) {
    if !shows(cx, "audio-panel") {
        click(rig, cx, "audio-badge");
    }
    if !shows(cx, "audio-0-bitrate") {
        click(rig, cx, "audio-encoding-toggle");
    }
    click(rig, cx, "audio-0-bitrate");
    cx.simulate_keystrokes(&format!("{} {digits}", primary("a")));
    cx.run_until_parked();
}

fn click_outside_the_panel(rig: &Rig, cx: &mut VisualTestContext) {
    cx.simulate_click(gpui::point(px(5.0), px(5.0)), Modifiers::none());
    settle_view(rig, cx);
}

fn with_an_encoded_title(cx: &mut TestAppContext) -> (Rig, VisualTestContext) {
    use abb_engine::session::{AudioEdit, SessionIntent};
    let (rig, mut cx) = imported(&["alpha"], cx);
    let title = cx.read(|cx| {
        let titles = &rig.link.parts.titles.read(cx).value.titles;
        titles[0].anchor.input_id.clone()
    });
    let reply = rig.reply(SessionIntent::SetTitleAudio {
        title_ids: vec![title],
        edit: AudioEdit::Intent(AudioIntent::Encode),
    });
    cx.update(|_, cx| rig.link.apply_reply(reply, cx));
    cx.update(|window, _| window.activate_window());
    settle_view(&rig, &mut cx);
    (rig, cx)
}

#[gpui::test]
fn a_typed_bitrate_is_saved_however_the_field_is_left(cx: &mut TestAppContext) {
    let (rig, mut cx) = with_an_encoded_title(cx);

    type_title_bitrate(&rig, &mut cx, "8 8");
    press(&mut cx, "tab");
    settle_view(&rig, &mut cx);
    assert_eq!(title_bitrate(&rig, &cx), 88, "Tab");
    assert!(shows(&mut cx, "audio-panel"));

    type_title_bitrate(&rig, &mut cx, "9 6");
    click_outside_the_panel(&rig, &mut cx);
    assert!(!shows(&mut cx, "audio-panel"));
    assert_eq!(title_bitrate(&rig, &cx), 96, "a click outside");

    type_title_bitrate(&rig, &mut cx, "8 0");
    click(&rig, &mut cx, "audio-panel-close");
    assert!(!shows(&mut cx, "audio-panel"));
    assert_eq!(title_bitrate(&rig, &cx), 80, "the close button");

    type_title_bitrate(&rig, &mut cx, "7 2");
    click(&rig, &mut cx, "audio-encoding-toggle");
    assert!(!shows(&mut cx, "audio-0-bitrate"));
    assert_eq!(title_bitrate(&rig, &cx), 72, "folding the settings away");
    assert!(cx.read(|cx| rig.link.notices.read(cx).refusal.is_none()));
}

#[gpui::test]
fn leaving_an_unusable_bitrate_says_so_and_escape_discards_a_typed_one(cx: &mut TestAppContext) {
    let (rig, mut cx) = with_an_encoded_title(cx);
    let before = title_bitrate(&rig, &cx);

    type_title_bitrate(&rig, &mut cx, "9 6");
    press(&mut cx, "escape");
    settle_view(&rig, &mut cx);
    assert!(!shows(&mut cx, "audio-panel"));
    assert_eq!(title_bitrate(&rig, &cx), before);
    assert!(cx.read(|cx| rig.link.notices.read(cx).refusal.is_none()));

    type_title_bitrate(&rig, &mut cx, "9 9 9 9");
    click_outside_the_panel(&rig, &mut cx);
    assert_eq!(title_bitrate(&rig, &cx), before);
    assert!(cx.read(|cx| rig.link.notices.read(cx).refusal.is_some()));
}

#[test]
fn sample_rate_labels_keep_the_full_rate() {
    use abb_engine::audio::SampleRateConfig;
    assert_eq!(
        crate::workspace::default_audio::sample_rate_label(SampleRateConfig::Explicit(22050)),
        "22.05 kHz"
    );
}
