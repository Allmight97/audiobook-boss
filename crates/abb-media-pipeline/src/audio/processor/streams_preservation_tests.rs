use super::assess_preservation;
use crate::audio::CodecFamily;
use abb_ffmpeg::CodecId as Id;

#[test]
fn a_source_keeps_its_codec_family_whether_or_not_it_can_be_copied() {
    const MP4: &str = "mov,mp4,m4a,3gp,3g2,mj2";
    for (extension, container, codec, can_preserve, family) in [
        ("m4b", MP4, Id::OPUS, true, Some(CodecFamily::Opus)),
        (
            "mka",
            "matroska,webm",
            Id::AAC,
            false,
            Some(CodecFamily::Aac),
        ),
        ("wav", MP4, Id::AAC, false, Some(CodecFamily::Aac)),
        ("mp3", "mp3", Id::MP3, false, None),
    ] {
        let source = assess_preservation(extension, container, codec);
        assert_eq!(source.can_preserve(), can_preserve, "{extension}");
        assert_eq!(source.codec_family(), family, "{extension}");
    }
}
