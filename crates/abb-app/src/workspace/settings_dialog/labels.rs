use crate::workspace::audio::{format_label, intent_label};
use crate::workspace::default_audio::encoder_label;
use abb_engine::app_settings::{ConcurrencyPreference, EncoderDefaults, OutputDefaults};
use abb_engine::audio::AudioIntent;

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
