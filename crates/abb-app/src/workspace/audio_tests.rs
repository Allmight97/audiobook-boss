use abb_engine::audio::{AudioIntent, AudiobookFormat, CodecFamily};
use abb_engine::session::SizeEstimate;

use super::{codec_label, estimate_text, format_label, intent_label};

#[test]
fn audio_labels_match_the_solid_encoder_copy() {
    assert_eq!(format_label(AudiobookFormat::M4b), "M4B");
    assert_eq!(format_label(AudiobookFormat::M4aOpus), "M4A");
    assert_eq!(format_label(AudiobookFormat::MkaOpus), "MKA");
    assert_eq!(codec_label(CodecFamily::Aac), "AAC");
    assert_eq!(codec_label(CodecFamily::Opus), "Opus");
    assert_eq!(intent_label(AudioIntent::Auto), "Default");
    assert_eq!(intent_label(AudioIntent::Preserve), "Keep original audio");
    assert_eq!(intent_label(AudioIntent::Encode), "User Preference");
}

#[test]
fn size_estimates_read_like_the_title_row() {
    assert_eq!(
        estimate_text(Some(&SizeEstimate::Bytes {
            bytes: 3 * 1024 * 1024
        })),
        Some("Est. ~ 3.0 MB".to_string())
    );
    assert_eq!(
        estimate_text(Some(&SizeEstimate::VariesWithAudio)),
        Some("Size varies with audio".to_string())
    );
    assert_eq!(estimate_text(None), None);
}
