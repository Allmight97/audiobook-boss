use abb_engine::audio::{
    AudioIntent, BitrateModeKind, ChannelConfig, EncoderType, FaacProfile, SampleRateConfig,
    FAAC_QUALITY_PRESETS,
};
use abb_engine::session::{AudioEdit, AudioRefusal, AudioSnapshot, FaacRateControl, SessionIntent};
use gpui::{div, prelude::*, px, AnyElement, Div, SharedString};

use super::audio::{bitrate_options, codec_label, format_label, intent_label};
use super::MenuToggle;
use crate::link::SessionLink;
use crate::theme::Theme;
use crate::ui::dropdown::Dropdown;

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

fn faac_rate_modes(allowed: &[BitrateModeKind]) -> Vec<FaacRateControl> {
    allowed
        .iter()
        .filter_map(|mode| match mode {
            BitrateModeKind::Abr => Some(FaacRateControl::Abr),
            BitrateModeKind::Vbr => Some(FaacRateControl::Vbr),
            BitrateModeKind::Cbr | BitrateModeKind::Cvbr => None,
        })
        .collect()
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

pub(super) fn refusal_text(refusal: &AudioRefusal) -> String {
    match refusal {
        AudioRefusal::Locked => "Audio settings are locked while work is running.".into(),
        AudioRefusal::NotAccepted { labels, .. } => format!(
            "Audio settings were not accepted for: {}",
            labels.join(", ")
        ),
    }
}

pub(super) struct Editor<'a> {
    pub prefix: &'static str,
    pub link: &'a SessionLink,
    pub open: Option<&'a str>,
    pub toggle: &'a dyn Fn(SharedString) -> MenuToggle,
    pub label: fn(&'static str, &Theme) -> Div,
    pub theme: &'a Theme,
}

impl Editor<'_> {
    fn row<T: Copy + PartialEq + 'static>(
        &self,
        (key, label): (&str, &'static str),
        values: impl IntoIterator<Item = T>,
        current: T,
        edit: fn(T) -> AudioEdit,
        name: impl Fn(T) -> String,
        disabled: bool,
    ) -> AnyElement {
        let id = SharedString::from(format!("{}-{key}", self.prefix));
        let values: Vec<_> = values.into_iter().collect();
        let selected = values.iter().position(|value| *value == current);
        let labels = values
            .iter()
            .map(|v| SharedString::from(name(*v)))
            .collect();
        let link = self.link.clone();
        let dropdown = Dropdown::new(id.clone(), label, labels, self.theme)
            .selected(selected)
            .disabled(disabled)
            .open(self.open == Some(id.as_ref()))
            .on_toggle((self.toggle)(id))
            .on_choose(move |index, _, cx| {
                if let Some(value) = values.get(index).copied() {
                    link.dispatch_session(SessionIntent::SetDefaultAudio { edit: edit(value) }, cx)
                        .detach();
                }
            });
        div()
            .flex()
            .flex_row()
            .items_center()
            .gap(px(8.0))
            .child(div().w(px(116.0)).child((self.label)(label, self.theme)))
            .child(dropdown)
            .into_any_element()
    }

    pub fn rows(&self, audio: &AudioSnapshot) -> Vec<AnyElement> {
        let choice = &audio.defaults.choice;
        let facts = &audio.defaults.facts;
        let mut rows = vec![
            self.row(
                ("format", "Output"),
                facts.format_options.iter().map(|opt| opt.format),
                choice.format,
                AudioEdit::Format,
                |format| format_with_codec(audio, format),
                false,
            ),
            self.row(
                ("intent", "Audio handling"),
                facts.intent_options.iter().copied(),
                choice.intent,
                AudioEdit::Intent,
                |intent| intent_label(intent).into(),
                false,
            ),
        ];
        if choice.intent == AudioIntent::Encode {
            self.conversion_rows(audio, &mut rows);
        }
        rows
    }

    fn conversion_rows(&self, audio: &AudioSnapshot, rows: &mut Vec<AnyElement>) {
        let choice = &audio.defaults.choice;
        let facts = &audio.defaults.facts;
        let encoders = facts
            .encoder_options
            .iter()
            .filter(|option| option.available)
            .map(|option| option.encoder);
        rows.push(self.row(
            ("encoder", "Encoder"),
            encoders,
            facts.effective_encoder,
            AudioEdit::Encoder,
            |encoder| encoder_label(encoder).into(),
            facts.encoder_locked,
        ));
        if facts.effective_encoder == EncoderType::NativeAac
            && !facts.native_speed_options.is_empty()
        {
            rows.push(self.row(
                ("native-speed", "NMR speed"),
                facts.native_speed_options.iter().copied(),
                choice.native_speed,
                AudioEdit::NativeSpeed,
                |speed| format!("Speed {speed}"),
                false,
            ));
        }
        let faac = facts.effective_encoder == EncoderType::Faac;
        if faac {
            rows.push(self.row(
                ("faac-profile", "Profile"),
                facts.faac_profiles.iter().copied(),
                choice.faac_profile,
                AudioEdit::FaacProfile,
                |profile| faac_profile_label(profile).into(),
                false,
            ));
            let rate_modes = faac_rate_modes(&facts.allowed_modes);
            if !rate_modes.is_empty() {
                rows.push(self.row(
                    ("faac-rate-control", "Rate control"),
                    rate_modes,
                    choice.faac_rate_control,
                    AudioEdit::RateControl,
                    |control| rate_control_label(control).into(),
                    false,
                ));
            }
        }
        if faac && choice.faac_rate_control == FaacRateControl::Vbr {
            rows.push(self.row(
                ("faac-quality", "Quality"),
                FAAC_QUALITY_PRESETS.iter().copied(),
                choice.faac_quality,
                AudioEdit::Quality,
                |q| format!("Q{q}"),
                false,
            ));
        } else {
            rows.push(self.row(
                ("bitrate", "Bitrate"),
                bitrate_options(facts),
                facts.bitrate_kbps,
                AudioEdit::Bitrate,
                |rate| format!("{rate} kbps"),
                false,
            ));
        }
        if facts.sample_rate_supported {
            let rates = std::iter::once(SampleRateConfig::Auto).chain(
                facts
                    .allowed_sample_rates
                    .iter()
                    .copied()
                    .map(SampleRateConfig::Explicit),
            );
            rows.push(self.row(
                ("sample-rate", "Sample Rate"),
                rates,
                choice.sample_rate,
                AudioEdit::SampleRate,
                sample_rate_label,
                false,
            ));
        }
        rows.push(self.row(
            ("channels", "Channels"),
            facts.channel_options.iter().copied(),
            choice.channels,
            AudioEdit::Channels,
            |channels| channels_label(channels).into(),
            false,
        ));
    }
}

fn format_with_codec(audio: &AudioSnapshot, format: abb_engine::audio::AudiobookFormat) -> String {
    let codec = audio
        .defaults
        .facts
        .format_options
        .iter()
        .find(|option| option.format == format)
        .map_or("", |option| codec_label(option.codec_family));
    format!("{} · {codec}", format_label(format))
}

pub(super) fn summary_text(audio: &AudioSnapshot) -> String {
    let choice = &audio.defaults.choice;
    format!(
        "{} · {}",
        format_with_codec(audio, choice.format),
        intent_label(choice.intent)
    )
}
