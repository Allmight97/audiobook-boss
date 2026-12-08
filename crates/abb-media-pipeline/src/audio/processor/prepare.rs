use crate::audio::AudioFile;
use crate::errors::{sanitize_path_for_display, MediaError, Result};
use crate::execution::preview_config;
use crate::execution::ProcessingContext;

use super::workspace::Workspace;
use super::ProcessingWorkflow;

fn validate_processing_inputs(files: &[AudioFile]) -> Result<Vec<f64>> {
    if files.is_empty() {
        return Err(MediaError::InvalidInput("No files to process".to_string()));
    }

    let mut durations = Vec::with_capacity(files.len());
    for file in files {
        let Some(probed) = file.probed() else {
            return Err(MediaError::FileValidation(format!(
                "Invalid file: {} - {}",
                sanitize_path_for_display(&file.path),
                file.error().unwrap_or("Unknown error")
            )));
        };
        let source = crate::audio::path_validation::validate_input_audio_path(&file.path)?;
        crate::metadata::validate_source_fingerprint(
            &std::fs::metadata(source)?,
            &probed.chapter_plan.source_fingerprint,
        )?;
        durations.push(probed.duration);
    }

    Ok(durations)
}

fn progress_total_duration(durations: Vec<f64>, preview: bool) -> f64 {
    if preview {
        preview_config::title_seconds(&durations)
    } else {
        durations.iter().sum()
    }
}

pub(super) fn prepare(
    context: &ProcessingContext,
    files: &[AudioFile],
) -> Result<ProcessingWorkflow> {
    let durations = validate_processing_inputs(files)?;
    let workspace = Workspace::open(context)?;
    if context.is_cancelled() {
        return Err(MediaError::cancelled());
    }
    Ok(ProcessingWorkflow {
        workspace,
        total_duration: progress_total_duration(durations, context.is_preview()),
    })
}

#[cfg(test)]
#[path = "prepare_tests.rs"]
mod tests;
