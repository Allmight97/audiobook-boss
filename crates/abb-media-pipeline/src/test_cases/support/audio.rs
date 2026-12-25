use crate::audio::{
    AacDecoder, AudioFile, AudioPreservation, AudioStatus, ProbedAudio, SourceDecoder,
};
use crate::metadata::ChapterPlan;
use std::path::PathBuf;

pub(crate) fn probed_audio() -> ProbedAudio {
    ProbedAudio {
        size: 1.0,
        duration: 1.0,
        format: "MP3".to_string(),
        bitrate: None,
        sample_rate: None,
        channels: None,
        codec_label: None,
        preservation: AudioPreservation::NotCopyable(None),
        join: Err("not inspected".to_string()),
        selected_decoder: SourceDecoder::Default,
        aac_decoder: AacDecoder::Auto,
        chapters: Vec::new(),
        chapter_plan: ChapterPlan {
            chapters: Vec::new(),
            from_cue: false,
            source_fingerprint: String::new(),
        },
        cue_source: None,
        has_cover: false,
        cover: None,
    }
}

pub(crate) fn ready(path: impl Into<PathBuf>, probed: ProbedAudio) -> AudioFile {
    AudioFile::new(path.into(), AudioStatus::Ready(Box::new(probed)))
}

pub(crate) fn probed(file: &AudioFile) -> &ProbedAudio {
    file.probed()
        .unwrap_or_else(|| panic!("{} is not ready: {:?}", file.path.display(), file.error()))
}

pub(crate) fn probed_mut(file: &mut AudioFile) -> &mut ProbedAudio {
    file.probed_mut().expect("a ready source")
}
