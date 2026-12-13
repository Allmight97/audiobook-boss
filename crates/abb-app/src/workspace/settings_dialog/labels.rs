use abb_engine::app_settings::{ConcurrencyPreference, EncoderDefaults, OutputDefaults};
use abb_engine::audio::{AudioIntent, ChannelConfig, EncoderType, FaacProfile, SampleRateConfig};
use abb_engine::session::{AudioRefusal, FaacRateControl};

use crate::workspace::audio::{format_label, intent_label};

pub(super) fn encoder_label(encoder: EncoderType) -> &'static str {
    match encoder {
        EncoderType::Auto => "Automatic",
        EncoderType::AacAt => "Apple AAC (AudioToolbox)",
        EncoderType::NativeAac => "FFmpeg Native AAC",
        EncoderType::Faac => "FAAC",
        EncoderType::Opus => "Opus",
    }
}

pub(super) fn faac_profile_label(profile: FaacProfile) -> &'static str {
    match profile {
        FaacProfile::Auto => "Automatic",
        FaacProfile::AacLc => "AAC-LC",
        FaacProfile::HeAacV1 => "HE-AAC v1",
    }
}

pub(super) fn rate_control_label(control: FaacRateControl) -> &'static str {
    match control {
        FaacRateControl::Abr => "Average bitrate (ABR)",
        FaacRateControl::Vbr => "Variable quality (VBR)",
    }
}

pub(super) fn sample_rate_label(rate: SampleRateConfig) -> String {
    match rate {
        SampleRateConfig::Auto => "Auto (keep source)".into(),
        SampleRateConfig::Explicit(hz) => format!("{:.1} kHz", f64::from(hz) / 1000.0),
    }
}

pub(super) fn channels_label(channels: ChannelConfig) -> &'static str {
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

pub(super) fn format_concurrency(preference: ConcurrencyPreference) -> String {
    match preference {
        ConcurrencyPreference::Auto => "Auto".into(),
        ConcurrencyPreference::Fixed(value) => format!("Fixed ({value})"),
    }
}

fn bitrate_mode_label(mode: impl std::fmt::Debug) -> String {
    let raw = format!("{mode:?}");
    match raw.as_str() {
        "Cbr" => "CBR".into(),
        "Cvbr" => "CVBR".into(),
        "Abr" => "ABR".into(),
        "VbrTarget" => "VBR".into(),
        _ => {
            if let Some(value) = raw
                .strip_prefix("Vbr(")
                .and_then(|rest| rest.strip_suffix(')'))
            {
                format!("VBR {value}")
            } else {
                raw
            }
        }
    }
}

pub(super) fn format_encoder_defaults(defaults: &EncoderDefaults) -> String {
    let prefix = format!(
        "{} • {}",
        format_label(defaults.format),
        intent_label(defaults.intent)
    );
    if defaults.intent == AudioIntent::Preserve {
        return prefix;
    }
    let encoder = &defaults.settings;
    format!(
        "{prefix} • {} • {} kbps • {}",
        encoder_label(encoder.encoder_type),
        encoder.bitrate_kbps,
        bitrate_mode_label(encoder.bitrate_mode),
    )
}

pub(super) fn format_output_defaults(defaults: &OutputDefaults) -> String {
    defaults
        .output_directory
        .clone()
        .unwrap_or_else(|| "Not set".into())
}
