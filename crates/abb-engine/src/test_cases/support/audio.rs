use abb_media_pipeline::audio::{
    AudioIntent, EncoderSettings, OutputAudio, SampleRateConfig, TitleAudioRequest,
};

pub(crate) fn default_m4b(intent: AudioIntent) -> TitleAudioRequest {
    TitleAudioRequest {
        output: OutputAudio::M4b {
            settings: EncoderSettings::default(),
        },
        intent,
        sample_rate: SampleRateConfig::Auto,
    }
}

pub(crate) fn probed_audio() -> abb_media_pipeline::audio::ProbedAudio {
    abb_media_pipeline::audio::ProbedAudio {
        size: 1.0,
        duration: 1.0,
        format: "MP3".to_string(),
        bitrate: None,
        sample_rate: None,
        channels: None,
        codec_label: None,
        preservation: abb_media_pipeline::audio::AudioPreservation::NotCopyable(None),
        join: Err("not inspected".to_string()),
        selected_decoder: abb_media_pipeline::audio::SourceDecoder::Default,
        aac_decoder: abb_media_pipeline::audio::AacDecoder::Auto,
        chapters: Vec::new(),
        chapter_plan: abb_media_pipeline::metadata::ChapterPlan {
            chapters: Vec::new(),
            from_cue: false,
            source_fingerprint: String::new(),
        },
        cue_source: None,
        has_cover: false,
        cover: None,
    }
}

pub(crate) fn ready(
    path: impl Into<std::path::PathBuf>,
    probed: abb_media_pipeline::audio::ProbedAudio,
) -> abb_media_pipeline::audio::AudioFile {
    abb_media_pipeline::audio::AudioFile::new(
        path.into(),
        abb_media_pipeline::audio::AudioStatus::Ready(Box::new(probed)),
    )
}

pub(crate) fn failed(error: &str) -> abb_media_pipeline::audio::AudioStatus {
    abb_media_pipeline::audio::AudioStatus::Failed {
        error: error.to_string(),
    }
}

pub(crate) fn probed(
    file: &abb_media_pipeline::audio::AudioFile,
) -> &abb_media_pipeline::audio::ProbedAudio {
    file.probed()
        .unwrap_or_else(|| panic!("{} is not ready: {:?}", file.path.display(), file.error()))
}

pub(crate) fn probed_mut(
    file: &mut abb_media_pipeline::audio::AudioFile,
) -> &mut abb_media_pipeline::audio::ProbedAudio {
    file.probed_mut().expect("a ready source")
}
