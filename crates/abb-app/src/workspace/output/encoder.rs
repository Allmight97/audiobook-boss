use abb_engine::audio::{
    AudioIntent, AudiobookFormat, ChannelConfig, EncoderType, FaacProfile, SampleRateConfig,
};
use abb_engine::session::{
    AudioChoice, AudioChoiceFacts, AudioEdit, AudioRefusal, AudioSnapshot, FaacRateControl,
    SessionIntent,
};
use gpui::{div, prelude::*, px, AnyElement, Context, SharedString};

use super::panel::OutputAndTagsPanel;
use crate::theme::{color, Theme};
use crate::ui::dropdown::Dropdown;
use crate::ui::{action_button, button, compact, field_label, muted, Tone, LABEL_TEXT};
use crate::workspace::audio::{bitrate_options, codec_label, format_label, intent_label};

const FAAC_QUALITIES: [u16; 3] = [50, 100, 200];

pub(super) fn encoder_label(encoder: EncoderType) -> &'static str {
    match encoder {
        EncoderType::Auto => "Automatic",
        EncoderType::AacAt => "Apple AAC (AudioToolbox)",
        EncoderType::NativeAac => "FFmpeg Native AAC",
        EncoderType::Faac => "FAAC",
        EncoderType::Opus => "Opus",
    }
}

fn faac_profile_label(profile: FaacProfile) -> &'static str {
    match profile {
        FaacProfile::Auto => "Automatic",
        FaacProfile::AacLc => "AAC-LC",
        FaacProfile::HeAacV1 => "HE-AAC v1",
    }
}

fn rate_control_label(control: FaacRateControl) -> &'static str {
    match control {
        FaacRateControl::Abr => "Average bitrate (ABR)",
        FaacRateControl::Vbr => "Variable quality (VBR)",
    }
}

fn sample_rate_label(rate: SampleRateConfig) -> String {
    match rate {
        SampleRateConfig::Auto => "Auto (keep source)".into(),
        SampleRateConfig::Explicit(hz) => format!("{:.1} kHz", f64::from(hz) / 1000.0),
    }
}

fn channels_label(channels: ChannelConfig) -> &'static str {
    match channels {
        ChannelConfig::Auto => "Auto (keep source)",
        ChannelConfig::Mono => "Mono (1 ch)",
        ChannelConfig::Stereo => "Stereo (2 ch)",
    }
}

fn refusal_text(refusal: &AudioRefusal) -> String {
    match refusal {
        AudioRefusal::Locked => "Audio settings are locked while work is running.".into(),
        AudioRefusal::NotAccepted { labels, .. } => format!(
            "Audio settings were not accepted for: {}",
            labels.join(", ")
        ),
    }
}

struct ChoiceSpec<T> {
    id: &'static str,
    label: &'static str,
    values: Vec<T>,
    current: T,
    edit: fn(T) -> AudioEdit,
    disabled: bool,
}

fn dropdown_row<T: Copy + PartialEq + 'static>(
    view: &OutputAndTagsPanel,
    spec: ChoiceSpec<T>,
    name: impl Fn(T) -> String,
    theme: &Theme,
    cx: &Context<OutputAndTagsPanel>,
) -> AnyElement {
    let ChoiceSpec {
        id,
        label,
        values,
        current,
        edit,
        disabled,
    } = spec;
    let labels = values
        .iter()
        .map(|value| SharedString::from(name(*value)))
        .collect();
    let selected = values.iter().position(|value| *value == current);
    let choose = cx.listener(move |view, index: &usize, _, cx| {
        if let Some(value) = values.get(*index).copied() {
            view.dispatch(SessionIntent::SetDefaultAudio { edit: edit(value) }, cx);
        }
    });
    let dropdown = Dropdown::new(id, label, labels, theme)
        .selected(selected)
        .disabled(disabled)
        .open(view.is_menu_open(id))
        .on_toggle(view.menu_toggle(id, cx))
        .on_choose(move |index, window, cx| choose(&index, window, cx));
    div()
        .flex()
        .flex_row()
        .items_center()
        .gap(px(8.0))
        .child(div().w(px(116.0)).child(field_label(label, theme)))
        .child(dropdown)
        .into_any_element()
}

fn faac_rows(
    view: &OutputAndTagsPanel,
    choice: &AudioChoice,
    facts: &AudioChoiceFacts,
    theme: &Theme,
    cx: &Context<OutputAndTagsPanel>,
) -> Vec<AnyElement> {
    let mut rows = vec![
        dropdown_row(
            view,
            ChoiceSpec {
                id: "enc-faac-profile",
                label: "Profile",
                values: facts.faac_profiles.clone(),
                current: choice.faac_profile,
                edit: AudioEdit::FaacProfile,
                disabled: false,
            },
            |profile| faac_profile_label(profile).into(),
            theme,
            cx,
        ),
        dropdown_row(
            view,
            ChoiceSpec {
                id: "enc-faac-rate-control",
                label: "Rate control",
                values: vec![FaacRateControl::Abr, FaacRateControl::Vbr],
                current: choice.faac_rate_control,
                edit: AudioEdit::RateControl,
                disabled: false,
            },
            |control| rate_control_label(control).into(),
            theme,
            cx,
        ),
    ];
    if choice.faac_rate_control == FaacRateControl::Vbr {
        rows.push(dropdown_row(
            view,
            ChoiceSpec {
                id: "enc-faac-quality",
                label: "Quality",
                values: FAAC_QUALITIES.to_vec(),
                current: choice.faac_quality,
                edit: AudioEdit::Quality,
                disabled: false,
            },
            |q| format!("Q{q}"),
            theme,
            cx,
        ));
    }
    rows
}

fn conversion_rows(
    view: &OutputAndTagsPanel,
    choice: &AudioChoice,
    facts: &AudioChoiceFacts,
    theme: &Theme,
    cx: &Context<OutputAndTagsPanel>,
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
            id: "enc-encoder",
            label: "Encoder",
            values: encoders,
            current: facts.effective_encoder,
            edit: AudioEdit::Encoder,
            disabled: facts.encoder_locked,
        },
        |encoder| encoder_label(encoder).into(),
        theme,
        cx,
    )];
    if facts.effective_encoder == EncoderType::NativeAac && !facts.native_speed_options.is_empty() {
        rows.push(dropdown_row(
            view,
            ChoiceSpec {
                id: "enc-native-speed",
                label: "NMR speed",
                values: facts.native_speed_options.clone(),
                current: choice.native_speed,
                edit: AudioEdit::NativeSpeed,
                disabled: false,
            },
            |speed| format!("Speed {speed}"),
            theme,
            cx,
        ));
    }
    let is_faac = facts.effective_encoder == EncoderType::Faac;
    if is_faac {
        rows.extend(faac_rows(view, choice, facts, theme, cx));
    }
    let show_quality = is_faac && choice.faac_rate_control == FaacRateControl::Vbr;
    if !show_quality {
        rows.push(dropdown_row(
            view,
            ChoiceSpec {
                id: "enc-bitrate",
                label: "Bitrate",
                values: bitrate_options(facts),
                current: facts.bitrate_kbps,
                edit: AudioEdit::Bitrate,
                disabled: false,
            },
            |rate| format!("{rate} kbps"),
            theme,
            cx,
        ));
    }
    if facts.sample_rate_supported {
        let mut rates = vec![SampleRateConfig::Auto];
        rates.extend(
            facts
                .allowed_sample_rates
                .iter()
                .copied()
                .map(SampleRateConfig::Explicit),
        );
        rows.push(dropdown_row(
            view,
            ChoiceSpec {
                id: "enc-sample-rate",
                label: "Sample Rate",
                values: rates,
                current: choice.sample_rate,
                edit: AudioEdit::SampleRate,
                disabled: false,
            },
            sample_rate_label,
            theme,
            cx,
        ));
    }
    rows.push(dropdown_row(
        view,
        ChoiceSpec {
            id: "enc-channels",
            label: "Channels",
            values: facts.channel_options.clone(),
            current: choice.channels,
            edit: AudioEdit::Channels,
            disabled: false,
        },
        |channels| channels_label(channels).into(),
        theme,
        cx,
    ));
    rows
}

pub(super) fn summary_text(audio: &AudioSnapshot) -> String {
    let choice = &audio.defaults.choice;
    let codec = audio
        .defaults
        .facts
        .format_options
        .iter()
        .find(|option| option.format == choice.format)
        .map_or("", |option| codec_label(option.codec_family));
    format!(
        "{} · {codec} · {}",
        format_label(choice.format),
        intent_label(choice.intent)
    )
}

pub(super) fn render(
    view: &OutputAndTagsPanel,
    audio: &AudioSnapshot,
    summary: String,
    theme: &Theme,
    cx: &Context<OutputAndTagsPanel>,
) -> AnyElement {
    let choice = &audio.defaults.choice;
    let facts = &audio.defaults.facts;
    let format_options = facts.format_options.clone();
    let formats: Vec<AudiobookFormat> = format_options.iter().map(|opt| opt.format).collect();
    let open = view.encoder_open;
    let header = div()
        .flex()
        .flex_row()
        .items_center()
        .gap(px(8.0))
        .child(field_label("Default Audio / Encoder", theme))
        .child(
            muted(summary, theme)
                .flex_1()
                .min_w(px(0.0))
                .overflow_hidden()
                .whitespace_nowrap()
                .text_ellipsis(),
        )
        .child(action_button(
            compact(button(
                "encoder-toggle",
                if open { "Done" } else { "Edit" },
                Tone::Secondary,
                theme,
            ))
            .debug_selector(|| "encoder-toggle".into()),
            true,
            cx.listener(|view, _, _, cx| {
                view.encoder_open = !view.encoder_open;
                cx.notify();
            }),
        ));
    let section = div()
        .debug_selector(|| "encoder-settings-panel".into())
        .flex()
        .flex_col()
        .gap(px(6.0))
        .pt(px(8.0))
        .border_t_1()
        .border_color(color(theme.border_primary))
        .child(header)
        .children(audio.refusal.as_ref().map(|refusal| {
            div()
                .debug_selector(|| "audio-edit-refusal".into())
                .text_size(px(LABEL_TEXT))
                .text_color(color(theme.text_error))
                .child(SharedString::from(refusal_text(refusal)))
        }));
    if !open {
        return section.into_any_element();
    }
    let mut section = section
        .child(dropdown_row(
            view,
            ChoiceSpec {
                id: "enc-format",
                label: "Output",
                values: formats,
                current: choice.format,
                edit: AudioEdit::Format,
                disabled: false,
            },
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
            ChoiceSpec {
                id: "enc-intent",
                label: "Audio handling",
                values: facts.intent_options.clone(),
                current: choice.intent,
                edit: AudioEdit::Intent,
                disabled: false,
            },
            |intent| intent_label(intent).into(),
            theme,
            cx,
        ));
    if choice.intent == AudioIntent::Encode {
        section = section.children(conversion_rows(view, choice, facts, theme, cx));
    }
    section.into_any_element()
}
