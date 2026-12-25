use super::*;
use crate::audio::settings_encoder::ALL_ENCODER_TYPES as ALL;

#[test]
fn every_encoder_type_has_one_codec_family() {
    for encoder in ALL {
        let families: Vec<_> = FORMATS
            .into_iter()
            .filter(|spec| spec.encoders.contains(&encoder))
            .map(|spec| spec.codec_family)
            .collect();
        assert!(!families.is_empty(), "{encoder:?} belongs to no format");
        assert!(families.iter().all(|family| *family == families[0]));
    }
}

#[test]
fn matroska_covers_its_muxer_name_and_demuxer_aliases() {
    for name in ["matroska", "matroska,webm"] {
        assert!(is_matroska_format(name), "{name}");
    }
    for name in ["webm", "mp4", "mov,mp4,m4a,3gp,3g2,mj2", "mp3", ""] {
        assert!(!is_matroska_format(name), "{name}");
    }
}
