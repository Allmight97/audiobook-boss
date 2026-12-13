use abb_engine::audio::{AudioIntent, AudiobookFormat, EncoderType, SampleRateConfig};
use abb_engine::session::{
    AudioChoice, AudioChoiceFacts, AudioEdit, AudioSnapshot, FaacRateControl, SessionIntent,
};
use gpui::{div, prelude::*, px, AnyElement, Context, SharedString};

use super::labels::{
    channels_label, encoder_label, faac_profile_label, rate_control_label, refusal_text,
    sample_rate_label,
};
use super::{section, AppSettingsModal};
use crate::theme::{color, Theme};
use crate::ui::dropdown::Dropdown;
use crate::ui::muted;
use crate::workspace::audio::{bitrate_options, codec_label, format_label, intent_label};

const FAAC_QUALITIES: [u16; 3] = [50, 100, 200];

struct ChoiceSpec<T> {
    id: &'static str,
    label: &'static str,
    values: Vec<T>,
    current: T,
    edit: fn(T) -> AudioEdit,
    disabled: bool,
}

impl<T> ChoiceSpec<T> {
    fn enabled(
        id: &'static str,
        label: &'static str,
        values: Vec<T>,
        current: T,
        edit: fn(T) -> AudioEdit,
    ) -> Self {
        Self {
            id,
            label,
            values,
            current,
            edit,
            disabled: false,
        }
    }
}

fn dropdown_row<T: Copy + PartialEq + 'static>(
    view: &AppSettingsModal,
    spec: ChoiceSpec<T>,
    name: impl Fn(T) -> String,
    theme: &Theme,
    cx: &Context<AppSettingsModal>,
) -> AnyElement {
    let labels = spec
        .values
        .iter()
        .map(|value| SharedString::from(name(*value)))
        .collect();
    let selected = spec.values.iter().position(|value| *value == spec.current);
    let values = spec.values;
    let edit = spec.edit;
    let choose = cx.listener(move |view, index: &usize, _, cx| {
        if let Some(value) = values.get(*index).copied() {
            view.dispatch_session(SessionIntent::SetDefaultAudio { edit: edit(value) }, cx);
        }
    });
    let dropdown = Dropdown::new(spec.id, spec.label, labels, theme)
        .selected(selected)
        .disabled(spec.disabled)
        .open(view.is_menu_open(spec.id))
        .on_toggle(view.menu_toggle(spec.id, cx))
        .on_choose(move |index, window, cx| choose(&index, window, cx));
    div()
        .flex()
        .flex_row()
        .items_center()
        .gap(px(8.0))
        .child(div().w(px(116.0)).child(muted(spec.label, theme)))
        .child(dropdown)
        .into_any_element()
}

fn faac_rows(
    view: &AppSettingsModal,
    choice: &AudioChoice,
    facts: &AudioChoiceFacts,
    theme: &Theme,
    cx: &Context<AppSettingsModal>,
) -> Vec<AnyElement> {
    let mut rows = vec![
        dropdown_row(
            view,
            ChoiceSpec::enabled(
                "settings-audio-faac-profile",
                "Profile",
                facts.faac_profiles.clone(),
                choice.faac_profile,
                AudioEdit::FaacProfile,
            ),
            |profile| faac_profile_label(profile).into(),
            theme,
            cx,
        ),
        dropdown_row(
            view,
            ChoiceSpec::enabled(
                "settings-audio-faac-rate-control",
                "Rate control",
                vec![FaacRateControl::Abr, FaacRateControl::Vbr],
                choice.faac_rate_control,
                AudioEdit::RateControl,
            ),
            |control| rate_control_label(control).into(),
            theme,
            cx,
        ),
    ];
    if choice.faac_rate_control == FaacRateControl::Vbr {
        rows.push(dropdown_row(
            view,
            ChoiceSpec::enabled(
                "settings-audio-faac-quality",
                "Quality",
                FAAC_QUALITIES.to_vec(),
                choice.faac_quality,
                AudioEdit::Quality,
            ),
            |quality| format!("Q{quality}"),
            theme,
            cx,
        ));
    }
    rows
}

fn conversion_rows(
    view: &AppSettingsModal,
    choice: &AudioChoice,
    facts: &AudioChoiceFacts,
    theme: &Theme,
    cx: &Context<AppSettingsModal>,
) -> Vec<AnyElement> {
    let encoders: Vec<EncoderType> = facts
        .encoder_options
        .iter()
        .filter(|option| option.available)
        .map(|option| option.encoder)
        .collect();
    let mut rows = vec![dropdown_row(
        view,
        ChoiceSpec {
            disabled: facts.encoder_locked,
            ..ChoiceSpec::enabled(
                "settings-audio-encoder",
                "Encoder",
                encoders,
                facts.effective_encoder,
                AudioEdit::Encoder,
            )
        },
        |encoder| encoder_label(encoder).into(),
        theme,
        cx,
    )];
    if facts.effective_encoder == EncoderType::NativeAac && !facts.native_speed_options.is_empty() {
        rows.push(dropdown_row(
            view,
            ChoiceSpec::enabled(
                "settings-audio-native-speed",
                "NMR speed",
                facts.native_speed_options.clone(),
                choice.native_speed,
                AudioEdit::NativeSpeed,
            ),
            |speed| format!("Speed {speed}"),
            theme,
            cx,
        ));
    }
    let is_faac = facts.effective_encoder == EncoderType::Faac;
    if is_faac {
        rows.extend(faac_rows(view, choice, facts, theme, cx));
    }
    if !(is_faac && choice.faac_rate_control == FaacRateControl::Vbr) {
        rows.push(dropdown_row(
            view,
            ChoiceSpec::enabled(
                "settings-audio-bitrate",
                "Bitrate",
                bitrate_options(facts),
                facts.bitrate_kbps,
                AudioEdit::Bitrate,
            ),
            |rate| format!("{rate} kbps"),
            theme,
            cx,
        ));
    }
    if facts.sample_rate_supported {
        let rates = std::iter::once(SampleRateConfig::Auto)
            .chain(
                facts
                    .allowed_sample_rates
                    .iter()
                    .copied()
                    .map(SampleRateConfig::Explicit),
            )
            .collect();
        rows.push(dropdown_row(
            view,
            ChoiceSpec::enabled(
                "settings-audio-sample-rate",
                "Sample Rate",
                rates,
                choice.sample_rate,
                AudioEdit::SampleRate,
            ),
            sample_rate_label,
            theme,
            cx,
        ));
    }
    rows.push(dropdown_row(
        view,
        ChoiceSpec::enabled(
            "settings-audio-channels",
            "Channels",
            facts.channel_options.clone(),
            choice.channels,
            AudioEdit::Channels,
        ),
        |channels| channels_label(channels).into(),
        theme,
        cx,
    ));
    rows
}

pub(super) fn render(
    view: &AppSettingsModal,
    audio: &AudioSnapshot,
    theme: &Theme,
    cx: &Context<AppSettingsModal>,
) -> AnyElement {
    let choice = &audio.defaults.choice;
    let facts = &audio.defaults.facts;
    let format_options = facts.format_options.clone();
    let formats: Vec<AudiobookFormat> = format_options.iter().map(|opt| opt.format).collect();
    let mut block = section("Audio defaults")
        .debug_selector(|| "app-settings-audio-defaults".into())
        .child(muted(
            "Used for newly imported titles. Existing titles keep their settings.",
            theme,
        ))
        .children(audio.refusal.as_ref().map(|refusal| {
            div()
                .debug_selector(|| "app-settings-audio-refusal".into())
                .text_sm()
                .text_color(color(theme.text_error))
                .child(SharedString::from(refusal_text(refusal)))
        }))
        .child(dropdown_row(
            view,
            ChoiceSpec::enabled(
                "settings-audio-format",
                "Output",
                formats,
                choice.format,
                AudioEdit::Format,
            ),
            move |format| {
                let codec = format_options
                    .iter()
                    .find(|option| option.format == format)
                    .map_or("", |option| codec_label(option.codec_family));
                format!("{} · {codec}", format_label(format))
            },
            theme,
            cx,
        ))
        .child(dropdown_row(
            view,
            ChoiceSpec::enabled(
                "settings-audio-intent",
                "Audio handling",
                facts.intent_options.clone(),
                choice.intent,
                AudioEdit::Intent,
            ),
            |intent| intent_label(intent).into(),
            theme,
            cx,
        ));
    if choice.intent == AudioIntent::Encode {
        block = block.children(conversion_rows(view, choice, facts, theme, cx));
    }
    block.into_any_element()
}
