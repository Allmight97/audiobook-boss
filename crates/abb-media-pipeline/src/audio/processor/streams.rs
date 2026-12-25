use super::decoder::AudioDecoder;
use super::faad_decoder::FaadDecoder;
use crate::audio::{AacDecoder, AudioPreservation};
use crate::errors::{sanitize_path_for_display, MediaError, Result};
use abb_ffmpeg::{profile, AudioShape, CodecId, Input, Rational};
use std::path::Path;

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum SourceDecoder {
    #[default]
    Default,
    Named(&'static str),
    Faad,
}

impl SourceDecoder {
    pub(in crate::audio) fn id(self) -> &'static str {
        match self {
            Self::Default => "default",
            Self::Named(name) => name,
            Self::Faad => "faad3",
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::Default => "FFmpeg default decoder",
            Self::Named("aac_at") => "Apple AAC",
            Self::Named(name) => name,
            Self::Faad => "FAAD3 (bundled)",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct AacDecoderAvailability {
    default_aac: bool,
    aac_at: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct AudioStreamParams {
    pub(super) index: usize,
    pub(super) codec: CodecId,
    pub(super) profile: i32,
    pub(super) sample_rate: i32,
    pub(super) bit_rate: i64,
    pub(super) time_base: Rational,
    pub(super) duration: Option<i64>,
    pub(super) extradata: Option<Vec<u8>>,
}

pub(super) fn open_input_context(path: &Path) -> Result<Input> {
    Input::open(path, &abb_ffmpeg::SecretOptions::default())
        .map(|opened| opened.input)
        .map_err(|e| {
            MediaError::General(format!(
                "Failed to open input file '{}': {}",
                sanitize_path_for_display(path),
                e
            ))
        })
}

pub(super) fn best_audio_stream(input: &Input, path: &Path) -> Result<AudioStreamParams> {
    input
        .best_audio_stream()
        .and_then(|index| {
            let stream = input.streams().into_iter().nth(index)?;
            Some(AudioStreamParams {
                index,
                codec: stream.codec,
                profile: stream.profile,
                sample_rate: stream.sample_rate,
                bit_rate: stream.bit_rate,
                time_base: stream.time_base,
                duration: stream.duration,
                extradata: input.stream_extradata(index),
            })
        })
        .ok_or_else(|| {
            MediaError::InvalidInput(format!(
                "No audio stream found in input file: {}",
                sanitize_path_for_display(path)
            ))
        })
}

fn detect_aac_decoder_availability() -> AacDecoderAvailability {
    AacDecoderAvailability {
        default_aac: abb_ffmpeg::has_decoder(CodecId::AAC),
        aac_at: cfg!(target_os = "macos") && abb_ffmpeg::has_decoder_named("aac_at"),
    }
}

fn build_named_aac_decoder_candidates(availability: AacDecoderAvailability) -> Vec<SourceDecoder> {
    let mut candidates = Vec::new();

    if cfg!(target_os = "macos") && availability.aac_at {
        candidates.push(SourceDecoder::Named("aac_at"));
    }

    candidates
}

fn build_aac_decoder_candidates(availability: AacDecoderAvailability) -> Vec<SourceDecoder> {
    let mut candidates = Vec::new();

    if availability.default_aac {
        candidates.push(SourceDecoder::Default);
    }

    candidates.extend(build_named_aac_decoder_candidates(availability));

    candidates
}

fn build_aac_decoder_candidates_for_object_type(
    availability: AacDecoderAvailability,
    audio_object_type: Option<u32>,
) -> Vec<SourceDecoder> {
    if audio_object_type == Some(42) && availability.aac_at {
        let mut candidates = build_named_aac_decoder_candidates(availability);
        if availability.default_aac {
            candidates.push(SourceDecoder::Default);
        }
        return candidates;
    }

    build_aac_decoder_candidates(availability)
}

fn faad_decodes(audio_object_type: Option<u32>) -> bool {
    matches!(audio_object_type, None | Some(2 | 5 | 29))
}

fn uses_faad(params: &AudioStreamParams, decoder: AacDecoder) -> bool {
    decoder == AacDecoder::Faad
        && params.codec == CodecId::AAC
        && faad_decodes(aac_object_type_from_parameters(params))
}

fn build_decoder_candidates_from_parameters(
    params: &AudioStreamParams,
    decoder: AacDecoder,
) -> Vec<SourceDecoder> {
    if params.codec != CodecId::AAC {
        return vec![SourceDecoder::Default];
    }
    if uses_faad(params, decoder) {
        return vec![SourceDecoder::Faad];
    }

    let availability = detect_aac_decoder_availability();
    let audio_object_type = aac_object_type_from_parameters(params);

    build_aac_decoder_candidates_for_object_type(availability, audio_object_type)
}

fn format_decoder_selection_failure(
    path: &Path,
    codec_label: Option<&str>,
    attempted_labels: &[&str],
    first_failure: &str,
) -> String {
    let attempted = if attempted_labels.is_empty() {
        "[none]".to_string()
    } else {
        attempted_labels.join(", ")
    };

    let format = codec_label.unwrap_or("audio");
    format!(
        "No available decoder could read this {format} file: '{}'. Attempted decoders: {}. First failure: {}",
        sanitize_path_for_display(path),
        attempted,
        first_failure
    )
}

pub(super) fn open_audio_decoder(
    input: &Input,
    params: &AudioStreamParams,
    candidate: SourceDecoder,
    path: &Path,
) -> Result<AudioDecoder> {
    if candidate == SourceDecoder::Faad {
        let bit_rate = params.bit_rate.max(0) as usize;
        let decoder = FaadDecoder::open(path, params.index, params.extradata.as_deref())?;
        return Ok(AudioDecoder::faad(decoder, params.time_base, bit_rate));
    }
    let named = match candidate {
        SourceDecoder::Named(name) => Some(name),
        SourceDecoder::Default | SourceDecoder::Faad => None,
    };
    open_ffmpeg_decoder(input, params.index, named, path).map(AudioDecoder::ffmpeg)
}

fn open_ffmpeg_decoder(
    input: &Input,
    stream_index: usize,
    named: Option<&'static str>,
    path: &Path,
) -> Result<abb_ffmpeg::AudioDecoder> {
    abb_ffmpeg::AudioDecoder::open(input, stream_index, named).map_err(|e| {
        MediaError::General(match (named, &e) {
            (Some(name), abb_ffmpeg::Error::CodecNotFound { .. }) => {
                format!("Requested decoder '{name}' is not available")
            }
            (Some(name), _) => format!(
                "Failed to open decoder '{}' for '{}': {}",
                name,
                sanitize_path_for_display(path),
                e
            ),
            (None, _) => format!(
                "Failed to open audio decoder for '{}': {}",
                sanitize_path_for_display(path),
                e
            ),
        })
    })
}

fn read_bits(data: &[u8], bit_offset: usize, bit_count: usize) -> Option<u32> {
    if bit_count == 0 {
        return Some(0);
    }

    let last_bit = bit_offset.checked_add(bit_count)?;
    if last_bit > data.len().checked_mul(8)? {
        return None;
    }

    let mut value = 0u32;
    for bit_index in 0..bit_count {
        let absolute_bit = bit_offset + bit_index;
        let byte = data[absolute_bit / 8];
        let shift = 7 - (absolute_bit % 8);
        let bit = (byte >> shift) & 1;
        value = (value << 1) | u32::from(bit);
    }

    Some(value)
}

fn parse_aac_audio_object_type(data: &[u8]) -> Option<u32> {
    let object_type = read_bits(data, 0, 5)?;
    if object_type == 31 {
        read_bits(data, 5, 6).map(|extended| 32 + extended)
    } else {
        Some(object_type)
    }
}

fn aac_audio_object_type_label(object_type: u32) -> Option<&'static str> {
    match object_type {
        1 => Some("AAC Main"),
        2 => Some("AAC-LC"),
        5 => Some("HE-AAC"),
        23 => Some("AAC-LD"),
        29 => Some("HE-AAC v2"),
        39 => Some("AAC-ELD"),
        42 => Some("USAC / xHE-AAC"),
        _ => None,
    }
}

fn aac_profile_label(profile: i32) -> Option<&'static str> {
    match profile {
        profile::AAC_MAIN => Some("AAC Main"),
        profile::AAC_LOW => Some("AAC-LC"),
        profile::AAC_HE => Some("HE-AAC"),
        profile::AAC_HE_V2 => Some("HE-AAC v2"),
        profile::AAC_LD => Some("AAC-LD"),
        profile::AAC_ELD => Some("AAC-ELD"),
        _ => None,
    }
}

fn friendly_codec_label_from_id(codec_id: CodecId) -> Option<String> {
    let label = match codec_id {
        CodecId::AAC => "AAC".to_string(),
        CodecId::MP3 => "MP3".to_string(),
        CodecId::FLAC => "FLAC".to_string(),
        CodecId::PCM_S16LE => "PCM S16LE".to_string(),
        CodecId::PCM_S24LE => "PCM S24LE".to_string(),
        CodecId::PCM_S32LE => "PCM S32LE".to_string(),
        CodecId::PCM_F32LE => "PCM F32LE".to_string(),
        CodecId::PCM_F64LE => "PCM F64LE".to_string(),
        id => {
            let raw = id.name();
            if raw.is_empty() || raw == "unknown" {
                return None;
            }
            raw.replace('_', "-").to_uppercase()
        }
    };

    Some(label)
}

fn aac_object_type_from_parameters(params: &AudioStreamParams) -> Option<u32> {
    if params.codec != CodecId::AAC {
        return None;
    }
    match params.profile {
        profile::AAC_HE => Some(5),
        profile::AAC_HE_V2 => Some(29),
        _ => params
            .extradata
            .as_deref()
            .and_then(parse_aac_audio_object_type)
            .or_else(|| aac_object_type_from_profile(params.profile)),
    }
}

fn aac_object_type_from_profile(profile: i32) -> Option<u32> {
    match profile {
        profile::AAC_MAIN
        | profile::AAC_LOW
        | profile::AAC_SSR
        | profile::AAC_LTP
        | profile::AAC_LD
        | profile::AAC_ELD
        | profile::AAC_USAC => u32::try_from(profile + 1).ok(),
        _ => None,
    }
}

fn aac_label_from_parameters(params: &AudioStreamParams) -> Option<&'static str> {
    aac_object_type_from_parameters(params).and_then(aac_audio_object_type_label)
}

pub(super) fn derive_codec_label(params: &AudioStreamParams, profile: i32) -> Option<String> {
    let codec_id = params.codec;

    if codec_id == CodecId::AAC {
        if let Some(label) = aac_label_from_parameters(params) {
            return Some(label.to_string());
        }

        if let Some(label) = aac_profile_label(profile) {
            return Some(label.to_string());
        }

        return Some("AAC".to_string());
    }

    friendly_codec_label_from_id(codec_id)
}

fn is_he_aac(params: &AudioStreamParams) -> bool {
    matches!(aac_object_type_from_parameters(params), Some(5 | 29))
}

pub(super) fn decoder_choices(
    input: &Input,
    params: &AudioStreamParams,
    aac_decoder: AacDecoder,
) -> Result<Vec<SourceDecoder>> {
    let window = super::he_timing::HeDecodeWindow::from_input(input, is_he_aac(params))?;
    Ok(if window.is_none() {
        build_decoder_candidates_from_parameters(params, aac_decoder)
    } else if uses_faad(params, aac_decoder) {
        vec![SourceDecoder::Faad]
    } else {
        vec![SourceDecoder::Default]
    })
}

pub(super) fn selection_failure(
    path: &Path,
    params: &AudioStreamParams,
    choices: &[SourceDecoder],
    first_failure: Option<&str>,
) -> MediaError {
    let codec_label = aac_label_from_parameters(params)
        .map(str::to_owned)
        .or_else(|| friendly_codec_label_from_id(params.codec));
    let attempted: Vec<_> = choices.iter().map(|choice| choice.id()).collect();
    MediaError::General(format_decoder_selection_failure(
        path,
        codec_label.as_deref(),
        &attempted,
        first_failure.unwrap_or("No decoder candidates available"),
    ))
}

pub(crate) fn assess_preservation(
    extension: &str,
    container_name: &str,
    codec_id: CodecId,
) -> AudioPreservation {
    let mp4_container = crate::audio::is_mp4_family_format(container_name);
    let supported_container_codec = (matches!(extension, "m4a" | "m4b")
        && mp4_container
        && matches!(codec_id, CodecId::AAC | CodecId::OPUS))
        || (extension == "mka"
            && crate::audio::is_matroska_format(container_name)
            && codec_id == CodecId::OPUS);
    match (
        supported_container_codec,
        crate::audio::CodecFamily::of_codec_id(codec_id),
    ) {
        (true, Some(family)) => AudioPreservation::Copyable(family),
        (false, family) | (true, family @ None) => AudioPreservation::NotCopyable(family),
    }
}

#[cfg(test)]
#[path = "streams_preservation_tests.rs"]
mod preservation_tests;

pub(crate) struct DecodingInput {
    pub(crate) input: Input,
    pub(crate) decoder: AudioDecoder,
    pub(crate) resampler: abb_ffmpeg::Resampler,
    pub(crate) stream_index: usize,
    pub(crate) decode_window: Option<super::he_timing::HeDecodeWindow>,
}

fn open_without_edit_list(path: &Path) -> Result<Input> {
    let he_access_units =
        |error| MediaError::General(format!("Cannot open HE-AAC access units: {error}"));
    let mut options = abb_ffmpeg::SecretOptions::default();
    options
        .push("ignore_editlist", "1")
        .map_err(he_access_units)?;
    Ok(Input::open(path, &options).map_err(he_access_units)?.input)
}

pub(crate) fn setup_decoder_and_resampler(
    input_path: &Path,
    encoder: &super::encoder::EncoderSession,
    source_decoder: SourceDecoder,
) -> Result<DecodingInput> {
    log::info!(
        "🔧 Setting up decoder for input file: {}",
        sanitize_path_for_display(input_path)
    );
    let mut input = open_input_context(input_path)?;
    let mut params = best_audio_stream(&input, input_path)?;
    let decode_window = super::he_timing::HeDecodeWindow::from_input(&input, is_he_aac(&params))?;
    if decode_window.is_some() {
        input = open_without_edit_list(input_path)?;
        params = best_audio_stream(&input, input_path)?;
    }
    let stream_index = params.index;
    let mut decoder = open_audio_decoder(&input, &params, source_decoder, input_path)?;
    log::info!(
        "✓ Audio decoder opened successfully (selected_id={} selected_label={})",
        source_decoder.id(),
        source_decoder.label()
    );

    decoder.log_open_and_summary(sanitize_path_for_display(input_path));
    log::info!("Creating resampler...");
    let output = AudioShape {
        format: encoder.format(),
        layout: encoder.channel_layout(),
        rate: encoder.rate(),
    };
    let resampler = create_resampler(&mut decoder, output).map_err(|e| {
        MediaError::General(format!(
            "Failed to create resampler for '{}': {}",
            sanitize_path_for_display(input_path),
            e
        ))
    })?;
    log::info!(
        "Input audio format: rate={}, channels={:?}, format={:?}",
        decoder.rate(),
        decoder.channel_layout(),
        decoder.format()
    );
    log::info!(
        "Output audio format: rate={}, channels={:?}, format={:?}",
        output.rate,
        output.layout,
        output.format
    );
    log::info!("✓ Resampler created successfully");

    log::info!(
        "🎉 Decoder and resampler setup completed for: {}",
        sanitize_path_for_display(input_path)
    );
    Ok(DecodingInput {
        input,
        decoder,
        resampler,
        stream_index,
        decode_window,
    })
}

fn resampler_options() -> std::result::Result<abb_ffmpeg::Tags, abb_ffmpeg::Error> {
    let mut options = abb_ffmpeg::Tags::default();
    options.push("rematrix_maxval", "1", abb_ffmpeg::Step::CreateResampler)?;
    Ok(options)
}

fn create_resampler(
    decoder: &mut AudioDecoder,
    output: AudioShape,
) -> std::result::Result<abb_ffmpeg::Resampler, abb_ffmpeg::Error> {
    decoder.resampler_to(output, &resampler_options()?)
}

#[cfg(test)]
#[path = "streams_tests.rs"]
mod tests;
