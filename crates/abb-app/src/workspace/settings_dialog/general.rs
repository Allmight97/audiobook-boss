use abb_engine::app_settings::{AcquisitionLane, SettingsIntent, SettingsSnapshot};
use abb_engine::audio::AacDecoder;
use gpui::{div, prelude::*, px, AnyElement, Context, FontWeight, SharedString};

use super::{checkbox_option, radio_option, section, AppSettingsModal};
use crate::theme::{color, Theme};
use crate::ui::{action_button, button, muted, panel, Tone};
use crate::workspace::text::recovery_text;

#[cfg(target_os = "macos")]
const QUIT_SHORTCUT: &str = "⌘Q";
#[cfg(not(target_os = "macos"))]
const QUIT_SHORTCUT: &str = "Ctrl+Q";

fn notice_block(heading: &'static str, body: String) -> gpui::Div {
    div()
        .flex()
        .flex_col()
        .gap(px(2.0))
        .child(div().font_weight(FontWeight::SEMIBOLD).child(heading))
        .child(div().text_sm().child(SharedString::from(body)))
}

pub(super) fn persistence_notice(
    settings: &SettingsSnapshot,
    theme: &Theme,
    cx: &Context<AppSettingsModal>,
) -> Option<AnyElement> {
    let recovery = settings
        .recovery
        .as_ref()
        .map(recovery_text)
        .filter(|text| !text.is_empty());
    let keep_awake = settings.keep_awake_warning.clone();
    let save_error = settings
        .save_error
        .as_ref()
        .map(|error| error.message.clone());
    if recovery.is_none() && keep_awake.is_none() && save_error.is_none() {
        return None;
    }
    let retry = save_error.map(|message| {
        div()
            .flex()
            .flex_row()
            .items_end()
            .gap(px(12.0))
            .child(div().flex_1().child(notice_block(
                "Settings haven't been saved",
                format!("Your current choices still apply for this session. {message}"),
            )))
            .child(action_button(
                button(
                    "app-settings-retry-save",
                    "Retry save",
                    Tone::Primary,
                    theme,
                )
                .debug_selector(|| "app-settings-retry-save".into()),
                true,
                cx.listener(|view, _, _, cx| view.dispatch_settings(SettingsIntent::Retry, cx)),
            ))
    });
    Some(
        panel(theme)
            .debug_selector(|| "app-settings-persistence-notice".into())
            .border_color(color(theme.border_focus))
            .children(recovery.map(|text| notice_block("Settings were reset", text)))
            .children(keep_awake.map(|text| notice_block("Keep-awake unavailable", text)))
            .children(retry)
            .into_any_element(),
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
    let choose_auto = cx.listener(|view, _: &(), _, cx| {
        view.dispatch_settings(
            SettingsIntent::SetAacDecoder {
                decoder: AacDecoder::Auto,
            },
            cx,
        );
    });
    let choose_faad = cx.listener(|view, _: &(), _, cx| {
        view.dispatch_settings(
            SettingsIntent::SetAacDecoder {
                decoder: AacDecoder::Faad,
            },
            cx,
        );
    });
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
                .child(radio_option(
                    "app-settings-aac-decoder-auto",
                    "app-settings-aac-decoder-auto",
                    "Auto (FFmpeg)",
                    current == AacDecoder::Auto,
                    false,
                    theme,
                    move |window, cx| choose_auto(&(), window, cx),
                ))
                .child(radio_option(
                    "app-settings-aac-decoder-faad",
                    "app-settings-aac-decoder-faad",
                    "FAAD3 (bundled)",
                    current == AacDecoder::Faad,
                    false,
                    theme,
                    move |window, cx| choose_faad(&(), window, cx),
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
    let choose_audible = cx.listener(|view, _: &(), _, cx| {
        view.dispatch_settings(
            SettingsIntent::SetDefaultAcquisitionLane {
                lane: AcquisitionLane::Audible,
            },
            cx,
        );
    });
    let choose_indexer = cx.listener(|view, _: &(), _, cx| {
        view.dispatch_settings(
            SettingsIntent::SetDefaultAcquisitionLane {
                lane: AcquisitionLane::Indexer,
            },
            cx,
        );
    });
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
                .child(radio_option(
                    "app-settings-default-lane-audible",
                    "app-settings-default-lane-audible",
                    "Audible",
                    current == AcquisitionLane::Audible,
                    false,
                    theme,
                    move |window, cx| choose_audible(&(), window, cx),
                ))
                .child(radio_option(
                    "app-settings-default-lane-indexer",
                    "app-settings-default-lane-indexer",
                    "Indexer",
                    current == AcquisitionLane::Indexer,
                    false,
                    theme,
                    move |window, cx| choose_indexer(&(), window, cx),
                )),
        )
        .into_any_element()
}
