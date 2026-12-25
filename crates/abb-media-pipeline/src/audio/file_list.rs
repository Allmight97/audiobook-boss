use super::{AacDecoder, AudioFile};
use crate::errors::{MediaError, Result};
use std::ops::ControlFlow;
use std::path::Path;

#[derive(Debug, Clone)]
pub struct FileListInfo {
    pub files: Vec<AudioFile>,
    pub total_duration: f64,
    pub total_size: f64,
    pub valid_count: usize,
    pub invalid_count: usize,
}

pub fn get_file_list_info<P: AsRef<Path> + Sync>(
    file_paths: &[P],
    aac_decoder: AacDecoder,
) -> Result<FileListInfo> {
    if file_paths.is_empty() {
        return Err(MediaError::InvalidInput(
            "No files provided for validation".to_string(),
        ));
    }
    let mut files = Vec::with_capacity(file_paths.len());
    super::inspect_files(file_paths, aac_decoder, |inspected| {
        files.push(inspected.file);
        ControlFlow::Continue(())
    });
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
