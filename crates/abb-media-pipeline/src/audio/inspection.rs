use std::collections::HashMap;
use std::fs;
use std::ops::ControlFlow;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use abb_ffmpeg::{IndexEntry, Input, StreamFacts};

use super::processor::{AudioReading, JoinShape};
use super::{AacDecoder, AudioFile, AudioStatus, FileListInfo, ProbedAudio};
use crate::errors::{MediaError, Result};
use crate::metadata::{AudiobookMetadata, ChapterSpec, CoverThumbnails, CueListings};

pub struct InspectedFile {
    pub file: AudioFile,
    pub tags: Option<AudiobookMetadata>,
    pub thumbnail: Option<CoverThumbnail>,
    pub stat: Option<fs::Metadata>,
}

pub enum CoverThumbnail {
    Shown(Arc<[u8]>),
    NoCover,
}

#[derive(Default)]
struct Shared {
    cues: CueListings,
    thumbnails: CoverThumbnails,
}

#[derive(Default)]
struct Found {
    path: PathBuf,
    title: Option<String>,
    artist: Option<String>,
    tags: Option<AudiobookMetadata>,
    thumbnail: Option<CoverThumbnail>,
    stat: Option<fs::Metadata>,
}

pub fn inspect_files<P: AsRef<Path> + Sync>(
    paths: &[P],
    aac_decoder: AacDecoder,
    deliver: impl FnMut(InspectedFile) -> ControlFlow<()>,
) {
    let shared = Shared::default();
    crate::in_order::for_each_in_order(
        paths,
        |path| inspect_file(path.as_ref(), aac_decoder, &shared),
        deliver,
    );
}

pub(crate) fn files_for_export(
    sources: &[(PathBuf, Option<&ProbedAudio>)],
    aac_decoder: AacDecoder,
) -> Result<Vec<AudioFile>> {
    let stale: Vec<&PathBuf> = sources
        .iter()
        .filter(|(path, imported)| {
            !imported.is_some_and(|read| read.aac_decoder == aac_decoder && still_holds(path, read))
        })
        .map(|(path, _)| path)
        .collect();
    if !stale.is_empty() {
        log::info!(
            "export_sources read_again={} of={}",
            stale.len(),
            sources.len()
        );
    }
    let mut read_again = HashMap::new();
    inspect_files(&stale, aac_decoder, |inspected| {
        read_again.insert(inspected.file.path.clone(), inspected.file);
        ControlFlow::Continue(())
    });
    if let Some(error) = read_again.values().find_map(unreadable) {
        return Err(error);
    }
    sources
        .iter()
        .map(
            |(path, imported)| match (read_again.remove(path), imported) {
                (Some(mut file), Some(imported)) => {
                    if let Some(fresh) = file.probed_mut() {
                        keep_chapter_choice(imported, fresh)?;
                    }
                    Ok(file)
                }
                (Some(file), None) => {
                    FileListInfo::check_cue_chapters(std::slice::from_ref(&file))?;
                    Ok(file)
                }
                (None, Some(imported)) => {
                    chapters_fit(&imported.chapter_plan.chapters, imported)?;
                    let kept = AudioStatus::Ready(Box::new((*imported).clone()));
                    Ok(AudioFile::new(path.clone(), kept))
                }
                (None, None) => Err(MediaError::InvalidInput(
                    "An audio source could not be read.".into(),
                )),
            },
        )
        .collect()
}

fn unreadable(file: &AudioFile) -> Option<MediaError> {
    let AudioStatus::Failed { error } = &file.status else {
        return None;
    };
    Some(MediaError::InvalidInput(format!(
        "'{}' could not be read again: {error}",
        crate::errors::sanitize_path_for_display(&file.path)
    )))
}

fn chapters_fit(chapters: &[ChapterSpec], read: &ProbedAudio) -> Result<()> {
    let end_ms = (read.duration * 1000.0).round() as i64;
    Ok(crate::metadata::validate_chapters(chapters, end_ms)?)
}

fn still_holds(path: &Path, read: &ProbedAudio) -> bool {
    crate::metadata::source_fingerprint(path)
        .is_ok_and(|current| current == read.chapter_plan.source_fingerprint)
}

fn keep_chapter_choice(imported: &ProbedAudio, fresh: &mut ProbedAudio) -> Result<()> {
    let unchanged =
        imported.chapter_plan.source_fingerprint == fresh.chapter_plan.source_fingerprint;
    let chapters = if unchanged || imported.chapter_plan.from_cue {
        imported.chapter_plan.chapters.clone()
    } else {
        fresh.chapters.clone()
    };
    chapters_fit(&chapters, fresh)?;
    fresh.chapter_plan.chapters = chapters;
    fresh.chapter_plan.from_cue = imported.chapter_plan.from_cue;
    fresh.cue_source.clone_from(&imported.cue_source);
    Ok(())
}

fn inspect_file(path: &Path, aac_decoder: AacDecoder, shared: &Shared) -> InspectedFile {
    let mut found = Found {
        path: path.to_path_buf(),
        ..Found::default()
    };
    let status = match read_once(&mut found, aac_decoder, shared) {
        Ok(probed) => AudioStatus::Ready(Box::new(probed)),
        Err(error) => AudioStatus::Failed {
            error: error.to_string(),
        },
    };
    let mut file = AudioFile::new(found.path, status);
    file.set_tag_title(found.title);
    file.set_artist(found.artist);
    InspectedFile {
        file,
        tags: found.tags,
        thumbnail: found.thumbnail,
        stat: found.stat,
    }
}

fn read_once(found: &mut Found, aac_decoder: AacDecoder, shared: &Shared) -> Result<ProbedAudio> {
    found.path = super::path_validation::validate_input_audio_path(&found.path)?;
    crate::metadata::recover_journal_if_present(&found.path)?;
    let stat = fs::metadata(&found.path).map_err(|error| {
        MediaError::FileValidation(format!("Cannot read file metadata: {error}"))
    })?;
    let fingerprint = crate::metadata::source_fingerprint_from_metadata(&stat)?;
    let path = found.path.clone();
    let format = super::extensions::audio_format_for_path(&path)?.label;

    let input = crate::metadata::open_input(&path)?;
    let stream = input
        .best_audio_stream()
        .and_then(|index| input.streams().into_iter().nth(index))
        .ok_or_else(|| MediaError::InvalidInput("No audio stream found".to_string()))?;
    let container_name = input.format_name();
    let index = super::is_mp4_family_format(&container_name)
        .then(|| input.index_entries(stream.index).unwrap_or_default());
    if let Some(index) = &index {
        check_audio_is_complete(index, stat.len())?;
    }
    let container_seconds = container_seconds(&input, &stream);
    let length_estimated = input.duration_is_estimated();
    let mut chapters = crate::metadata::read_chapters(&input);
    let (title, artist) = crate::metadata::display_tags(&input.tags());
    let tags = crate::metadata::metadata_of_input(&input, &path);
    let has_picture = crate::metadata::has_attached_picture(&input);
    let join = super::processor::read_join(&input, &path, index.as_deref().unwrap_or_default());

    let reading = super::processor::read_audio(input, &path, aac_decoder, length_estimated)?;
    let (duration, length_estimated) = match reading.measured_seconds {
        Some(seconds) => (seconds, false),
        None => (container_seconds, length_estimated),
    };
    if duration <= 0.0 {
        return Err(MediaError::InvalidInput(
            "Audio file has invalid duration (0 seconds)".to_string(),
        ));
    }
    log::debug!(
        "inspect_file source_path={path:?} selected_decoder_id={}",
        reading.decoder.id()
    );
    let (chapter_plan, cue_source) = crate::metadata::inspect_chapter_source(
        &path,
        crate::metadata::ChapterReading {
            duration_ms: (duration * 1000.0).round() as i64,
            length_estimated,
            source_fingerprint: fingerprint,
        },
        &mut chapters,
        &shared.cues,
    )?;

    let size = stat.len() as f64;
    found.stat = Some(stat);
    found.title = title;
    found.artist = artist;
    let has_cover = keep_tags(found, tags, shared) || has_picture;
    Ok(ProbedAudio {
        size,
        duration,
        format: format.to_string(),
        bitrate: reading.bitrate,
        sample_rate: Some(reading.sample_rate),
        channels: Some(reading.channels),
        preservation: super::processor::assess_preservation(
            &path
                .extension()
                .and_then(|value| value.to_str())
                .unwrap_or_default()
                .to_ascii_lowercase(),
            &container_name,
            reading.codec_id,
        ),
        join: join_unless_trimmed(join, &reading),
        codec_label: reading.codec_label,
        selected_decoder: reading.decoder,
        aac_decoder,
        chapters,
        chapter_plan,
        cue_source,
        has_cover,
        cover: None,
    })
}

fn keep_tags(found: &mut Found, tags: Result<AudiobookMetadata>, shared: &Shared) -> bool {
    let mut tags = match tags {
        Ok(tags) => tags,
        Err(error) => {
            log::warn!("inspect_file step=tags status=failed err={error}");
            return true;
        }
    };
    let cover = tags.cover_art.take();
    found.thumbnail = match &cover {
        Some(cover) => shared.thumbnails.render(cover).map(CoverThumbnail::Shown),
        None => Some(CoverThumbnail::NoCover),
    };
    found.tags = Some(tags);
    cover.is_some()
}

fn join_unless_trimmed(
    join: Result<JoinShape>,
    reading: &AudioReading,
) -> std::result::Result<JoinShape, String> {
    match join {
        Ok(_) if !reading.starts_untrimmed => Err(super::processor::trimmed_join().to_string()),
        Ok(shape) => Ok(shape),
        Err(error) => Err(error.to_string()),
    }
}

fn container_seconds(input: &Input, stream: &StreamFacts) -> f64 {
    if let Some(container) = input.duration_micros().filter(|micros| *micros > 0) {
        return container as f64 / 1_000_000.0;
    }
    stream
        .duration
        .filter(|ticks| *ticks > 0)
        .map_or(0.0, |ticks| {
            ticks as f64 * f64::from(stream.time_base.numerator)
                / f64::from(stream.time_base.denominator)
        })
}

fn check_audio_is_complete(index: &[IndexEntry], file_size: u64) -> Result<()> {
    let complete = index.iter().all(|entry| {
        u64::try_from(entry.position)
            .ok()
            .zip(u64::try_from(entry.size).ok())
            .and_then(|(position, size)| position.checked_add(size))
            .is_some_and(|end| end <= file_size)
    });
    if complete {
        return Ok(());
    }
    Err(MediaError::InvalidInput(
        "MP4 audio is incomplete or truncated: invalid indexed audio byte range.".into(),
    ))
}

#[cfg(test)]
#[path = "inspection_tests.rs"]
mod tests;
