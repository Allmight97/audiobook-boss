use crate::workspace::audio::{format_label, intent_label};
use crate::workspace::default_audio::encoder_label;
use abb_engine::app_settings::{ConcurrencyPreference, EncoderDefaults, OutputDefaults};
use abb_engine::audio::{AudioIntent, BitrateMode};

pub(super) fn format_concurrency(preference: ConcurrencyPreference) -> String {
    match preference {
        ConcurrencyPreference::Auto => "Auto".into(),
        ConcurrencyPreference::Fixed(value) => format!("Fixed ({value})"),
    }
}

fn bitrate_mode_label(mode: BitrateMode) -> String {
    match mode {
        BitrateMode::Cbr => "CBR".into(),
        BitrateMode::Cvbr => "CVBR".into(),
        BitrateMode::Abr => "ABR".into(),
        BitrateMode::VbrTarget => "VBR".into(),
        BitrateMode::Vbr(quality) => format!("VBR {quality}"),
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
