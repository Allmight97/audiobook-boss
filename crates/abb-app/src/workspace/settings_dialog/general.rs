use abb_engine::app_settings::{AcquisitionLane, SettingsIntent, SettingsSnapshot};
use abb_engine::audio::AacDecoder;
use gpui::{div, prelude::*, px, AnyElement, Context};

use super::{checkbox_option, radio_option, section, AppSettingsModal};
use crate::theme::Theme;
use crate::ui::muted;

#[cfg(target_os = "macos")]
const QUIT_SHORTCUT: &str = "⌘Q";
#[cfg(not(target_os = "macos"))]
const QUIT_SHORTCUT: &str = "Ctrl+Q";

pub(super) fn persistence_notice(
    settings: &SettingsSnapshot,
    theme: &Theme,
    cx: &Context<AppSettingsModal>,
) -> Option<AnyElement> {
    crate::workspace::notices::persistence_notice(
        settings,
        theme,
        "app-settings-persistence-notice",
        cx.listener(|view, _, _, cx| view.dispatch_settings(SettingsIntent::Retry, cx)),
    )
}

pub(super) fn power(
    settings: &SettingsSnapshot,
    theme: &Theme,
    cx: &Context<AppSettingsModal>,
) -> AnyElement {
    let toggle = cx.listener(|view, enabled: &bool, _, cx| {
        view.dispatch_settings(SettingsIntent::SetKeepAwake { enabled: *enabled }, cx);
    });
    section("Power")
        .child(checkbox_option(
            "app-settings-keep-awake",
            "app-settings-keep-awake",
            "Keep computer awake while working",
            settings.settings.keep_awake_while_working,
            theme,
            move |enabled, window, cx| toggle(&enabled, window, cx),
        ))
        .child(muted(
            "During encoding, Audible acquisition, Indexer handoff, and metadata saves. \
             The display can sleep normally; ABB being open and idle does not keep the computer awake.",
            theme,
        ))
        .into_any_element()
}

pub(super) fn quitting(
    settings: &SettingsSnapshot,
    theme: &Theme,
    cx: &Context<AppSettingsModal>,
) -> AnyElement {
    let toggle = cx.listener(|view, enabled: &bool, _, cx| {
        view.dispatch_settings(SettingsIntent::SetPressQuitTwice { enabled: *enabled }, cx);
    });
    section("Quitting")
        .child(checkbox_option(
            "app-settings-press-quit-twice",
            "app-settings-press-quit-twice",
            format!("Press {QUIT_SHORTCUT} twice to quit"),
            settings.settings.press_quit_twice,
            theme,
            move |enabled, window, cx| toggle(&enabled, window, cx),
        ))
        .child(muted(
            format!(
                "The first press shows a reminder, so a stray {QUIT_SHORTCUT} does not close ABB. \
                 If work is running, ABB asks before it quits."
            ),
            theme,
        ))
        .into_any_element()
}

pub(super) fn decoding(
    settings: &SettingsSnapshot,
    theme: &Theme,
    cx: &Context<AppSettingsModal>,
) -> AnyElement {
    let current = settings.settings.aac_decoder;
    let option = |id, label, decoder| {
        let intent = SettingsIntent::SetAacDecoder { decoder };
        radio_option(id, label, current == decoder, false, intent, theme, cx)
    };
    section("Decoding")
        .child(muted(
            "Which decoder reads AAC audio (M4B, M4A, AAC) when titles are imported, previewed, \
             and exported. FAAD3 is a new decoder bundled for testing. It reads AAC-LC and HE-AAC; \
             other AAC kinds, such as xHE-AAC, still use Auto. A file FAAD3 should read but cannot \
             fails instead of switching decoders. Titles already in the list keep the facts read \
             when they were imported.",
            theme,
        ))
        .child(
            div()
                .flex()
                .flex_col()
                .gap(px(4.0))
                .child(option(
                    "app-settings-aac-decoder-auto",
                    "Auto (FFmpeg)",
                    AacDecoder::Auto,
                ))
                .child(option(
                    "app-settings-aac-decoder-faad",
                    "FAAD3 (bundled)",
                    AacDecoder::Faad,
                )),
        )
        .into_any_element()
}

pub(super) fn import_lane(
    settings: &SettingsSnapshot,
    theme: &Theme,
    cx: &Context<AppSettingsModal>,
) -> AnyElement {
    let current = settings.settings.default_acquisition_lane;
    let option = |id, label, lane| {
        let intent = SettingsIntent::SetDefaultAcquisitionLane { lane };
        radio_option(id, label, current == lane, false, intent, theme, cx)
    };
    section("Import")
        .child(muted(
            "Choose which source the Import button opens by default. \
             Use the caret to pick the other source any time.",
            theme,
        ))
        .child(
            div()
                .flex()
                .flex_col()
                .gap(px(4.0))
                .child(option(
                    "app-settings-default-lane-audible",
                    "Audible",
                    AcquisitionLane::Audible,
                ))
                .child(option(
                    "app-settings-default-lane-indexer",
                    "Indexer",
                    AcquisitionLane::Indexer,
                )),
        )
        .into_any_element()
}
