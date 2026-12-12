use super::{AacDecoder, AudioFile, AudioStatus, ProbedAudio};
use crate::errors::{MediaError, Result};
use std::fs;
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, serde::Serialize, specta::Type)]
#[serde(rename_all = "camelCase")]
pub struct FileListInfo {
    pub files: Vec<AudioFile>,
    #[specta(type = specta_typescript::Number)]
    pub total_duration: f64,
    #[specta(type = specta_typescript::Number)]
    pub total_size: f64,
    #[specta(type = specta_typescript::Number)]
    pub valid_count: usize,
    #[specta(type = specta_typescript::Number)]
    pub invalid_count: usize,
}

#[derive(Default)]
struct Found {
    path: PathBuf,
    title: Option<String>,
    artist: Option<String>,
}

fn validate_single_file(path: &Path, aac_decoder: AacDecoder) -> AudioFile {
    let mut found = Found {
        path: path.to_path_buf(),
        ..Found::default()
    };
    let status = match probe(&mut found, aac_decoder) {
        Ok(probed) => AudioStatus::Ready(Box::new(probed)),
        Err(error) => AudioStatus::Failed { error },
    };
    let mut file = AudioFile::new(found.path, status);
    file.set_tag_title(found.title);
    file.set_artist(found.artist);
    file
}

fn probe(found: &mut Found, aac_decoder: AacDecoder) -> std::result::Result<ProbedAudio, String> {
    found.path = crate::audio::path_validation::validate_input_audio_path(&found.path)
        .map_err(|error| error.to_string())?;
    crate::metadata::recover_journal_if_present(&found.path).map_err(|error| error.to_string())?;
    let file_size = fs::metadata(&found.path)
        .map_err(|error| format!("Cannot read file metadata: {error}"))?
        .len();
    validate_audio_format(found, file_size, aac_decoder).map_err(|error| error.to_string())
}

fn validate_mp4_audio_extent(
    input: &abb_ffmpeg::Input,
    audio_stream: usize,
    file_size: u64,
) -> Result<()> {
    if !crate::audio::is_mp4_family_format(&input.format_name()) {
        return Ok(());
    }
    let incomplete = || {
        MediaError::InvalidInput(
            "MP4 audio is incomplete or truncated: invalid indexed audio byte range.".into(),
        )
    };
    for (position, size) in input
        .indexed_byte_ranges(audio_stream)
        .ok_or_else(incomplete)?
    {
        let position = u64::try_from(position).map_err(|_| incomplete())?;
        let size = u64::try_from(size).map_err(|_| incomplete())?;
        let end = position.checked_add(size).ok_or_else(incomplete)?;
        if end > file_size {
            return Err(incomplete());
        }
    }
    Ok(())
}

fn validate_audio_format(
    found: &mut Found,
    file_size: u64,
    aac_decoder: AacDecoder,
) -> Result<ProbedAudio> {
    let path = found.path.as_path();
    let format = crate::audio::extensions::audio_format_for_path(path)?.label;

    let (duration, length_estimated, chapters, (tag_title, tag_artist), container_name) = {
        let ictx = crate::metadata::open_input(path)?;
        let audio_stream = ictx
            .best_audio_stream()
            .and_then(|index| ictx.streams().into_iter().nth(index))
            .ok_or_else(|| MediaError::InvalidInput("No audio stream found".to_string()))?;
        validate_mp4_audio_extent(&ictx, audio_stream.index, file_size)?;
        let duration = match ictx.duration_micros() {
            Some(container) if container > 0 => container as f64 / 1_000_000.0,
            _ => match audio_stream.duration {
                Some(stream_dur) if stream_dur > 0 => {
                    let tb = audio_stream.time_base;
                    stream_dur as f64 * (tb.numerator as f64 / tb.denominator as f64)
                }
                _ => 0.0,
            },
        };
        let chapters = crate::metadata::read_chapters(&ictx);
        let display_tags = crate::metadata::display_tags(&ictx.tags());
        let container_name = ictx.format_name();
        let length_estimated = ictx.duration_is_estimated();
        (
            duration,
            length_estimated,
            chapters,
            display_tags,
            container_name,
        )
    };

    let measured = if length_estimated {
        crate::audio::processor::measured_length_seconds(path, aac_decoder)?
    } else {
        None
    };
    let (duration, length_estimated) =
        measured.map_or((duration, length_estimated), |seconds| (seconds, false));

    if duration <= 0.0 {
        return Err(MediaError::InvalidInput(
            "Audio file has invalid duration (0 seconds)".to_string(),
        ));
    }

    let inspection = crate::audio::processor::inspect_audio_decoder(path, aac_decoder)?;
    let selected_decoder = inspection.selected_decoder;
    log::debug!(
        "validate_audio_format source_path={:?} selected_decoder_id={} selected_decoder={}",
        path,
        selected_decoder.decoder_id.as_str(),
        selected_decoder.decoder_label.as_str()
    );

    found.title = tag_title;
    found.artist = tag_artist;
    let mut chapters = chapters;
    let (chapter_plan, cue_source) = crate::metadata::inspect_chapter_source(
        path,
        (duration * 1000.0).round() as i64,
        length_estimated,
        &mut chapters,
    )?;
    Ok(ProbedAudio {
        size: file_size as f64,
        duration,
        format: format.to_string(),
        bitrate: inspection.bitrate,
        sample_rate: Some(inspection.sample_rate),
        channels: Some(inspection.channels),
        codec_label: inspection.codec_label,
        preservation: crate::audio::processor::assess_preservation(
            &path
                .extension()
                .and_then(|value| value.to_str())
                .unwrap_or_default()
                .to_ascii_lowercase(),
            &container_name,
            inspection.codec_id,
        ),
        selected_decoder: selected_decoder.decoder_label,
        chapters,
        chapter_plan,
        cue_source,
        cover: None,
    })
}

pub fn get_file_list_info<P: AsRef<Path>>(
    file_paths: &[P],
    aac_decoder: AacDecoder,
) -> Result<FileListInfo> {
    let mut files = Vec::new();

    if file_paths.is_empty() {
        return Err(MediaError::InvalidInput(
            "No files provided for validation".to_string(),
        ));
    }

    for path in file_paths {
        files.push(validate_single_file(path.as_ref(), aac_decoder));
    }
    Ok(FileListInfo::from_files(files))
}

fn cue_review_error(cue: &crate::metadata::CueSource) -> MediaError {
    MediaError::InvalidInput(format!(
        "Review {}: confirm its timestamp interpretation or ignore the CUE before converting.",
        cue.file_name
    ))
}

impl FileListInfo {
    pub fn check_cue_chapters(files: &[AudioFile]) -> Result<()> {
        let unreviewed = files
            .iter()
            .filter_map(AudioFile::probed)
            .filter_map(|probed| probed.cue_source.as_ref())
            .find(|cue| {
                matches!(
                    cue.status,
                    crate::metadata::CueStatus::NeedsConfirmation
                        | crate::metadata::CueStatus::Invalid
                )
            });
        if let Some(cue) = unreviewed {
            return Err(cue_review_error(cue));
        }
        if files.len() > 1
            && files
                .iter()
                .filter_map(AudioFile::probed)
                .any(|probed| probed.chapter_plan.from_cue)
        {
            return Err(MediaError::InvalidInput(
                "Merging CUE-bearing inputs is not supported. Separate the titles or ignore CUE chapters."
                    .into(),
            ));
        }
        Ok(())
    }

    pub fn from_files(files: Vec<AudioFile>) -> Self {
        let mut total_duration = 0.0;
        let mut total_size = 0.0;
        let mut valid_count = 0;
        let mut invalid_count = 0;
        for file in &files {
            if let Some(probed) = file.probed() {
                total_duration += Some(probed.duration)
                    .filter(|value| value.is_finite())
                    .unwrap_or(0.0);
                total_size += Some(probed.size)
                    .filter(|value| value.is_finite())
                    .unwrap_or(0.0);
                valid_count += 1;
            } else {
                invalid_count += 1;
            }
        }
        Self {
            files,
            total_duration,
            total_size,
            valid_count,
            invalid_count,
        }
    }
}

pub fn apply_chapter_plans(
    files: &mut FileListInfo,
    plans: Option<&std::collections::HashMap<String, crate::metadata::ChapterPlan>>,
) -> Result<()> {
    for file in &mut files.files {
        let path = file.path.clone();
        let Some(probed) = file.probed_mut() else {
            continue;
        };
        let accepted = plans.and_then(|plans| path.to_str().and_then(|key| plans.get(key)));
        if let Some(plan) = accepted {
            crate::metadata::validate_chapter_plan(
                &path,
                (probed.duration * 1000.0).round() as i64,
                plan,
            )?;
            probed.chapter_plan = plan.clone();
            probed.cue_source = None;
        } else if let Some(cue) = &probed.cue_source {
            return Err(cue_review_error(cue));
        }
    }
    Ok(())
}

#[cfg(test)]
#[path = "file_list_tests.rs"]
mod tests;
