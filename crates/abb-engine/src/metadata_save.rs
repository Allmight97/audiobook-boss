use crate::host::Host;
use crate::work_runtime::{InlineRunTerminal, WorkRuntime};
use crate::{AppError, AppErrorEnvelope, Result};
use abb_media_pipeline::audio::validate_input_audio_path;
use abb_media_pipeline::errors::sanitize_path_str_for_display;
use abb_media_pipeline::metadata::MetadataIntentPatch;
use abb_media_pipeline::processing::{
    CancellationChecker, EventStage, OperationResultSummary, ProcessResultStatus, ProgressEvent,
};
use std::path::PathBuf;

const METADATA_SAVE_CANCELLED_MESSAGE: &str = "Metadata save cancelled.";

#[derive(Debug, Clone)]
pub(crate) struct SaveItem {
    pub(crate) path: PathBuf,
    pub(crate) patch: MetadataIntentPatch,
    pub(crate) revision: u64,
}

#[derive(Debug, Clone)]
pub(crate) struct WriteOutcome {
    pub(crate) item: SaveItem,
    pub(crate) written: bool,
    pub(crate) rewrite: Option<Rewrite>,
}

impl WriteOutcome {
    pub(crate) fn failed(item: SaveItem) -> Self {
        Self {
            item,
            written: false,
            rewrite: None,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Rewrite {
    pub before: String,
    pub after: String,
    pub after_bytes: u64,
}

pub(crate) struct MetadataSaveBatchResult {
    pub summary: OperationResultSummary,
    pub outcomes: Vec<WriteOutcome>,
    children: Vec<(usize, ProcessResultStatus, String)>,
}

#[derive(Debug, Clone)]
struct MetadataSaveProgress {
    input_index: usize,
    file_path: String,
    stage: EventStage,
    percentage: f32,
    message: String,
}

pub(crate) async fn save_metadata_batch(
    host: &Host,
    runtime: &WorkRuntime,
    registry: &crate::ManagedJobRegistry,
    items: &[SaveItem],
) -> Result<MetadataSaveBatchResult> {
    if items.is_empty() {
        return Err(AppError::InvalidInput(
            "No metadata changes to save".to_string(),
        ));
    }

    let file_paths: Vec<String> = items
        .iter()
        .map(|item| item.path.to_string_lossy().into_owned())
        .collect();
    let (operation_id, cancel_token) = runtime.begin_metadata_save_operation(host, &file_paths)?;

    let job = abb_media_pipeline::processing::RegisteredJob::without_permit(registry);
    let _active_work = host.begin_active_work();
    let cancellation = CancellationChecker::new(cancel_token);

    let batch = save_metadata_batch_impl(items, cancellation, save_metadata_item, |progress| {
        runtime.record_metadata_save_progress(
            host,
            &operation_id,
            &metadata_save_progress_event(progress),
        );
    })
    .await;

    job.complete();
    let run = InlineRunTerminal {
        summary: &batch.summary,
        children: &batch.children,
    };
    if let Err(error) = runtime.finish_metadata_save_operation(host, &operation_id, run) {
        log::error!("Could not report metadata save results: {error}");
    }
    Ok(batch)
}

async fn save_metadata_batch_impl<F>(
    items: &[SaveItem],
    cancellation: CancellationChecker,
    writer: fn(&str, MetadataIntentPatch) -> Result<Option<Rewrite>>,
    mut emit_progress: F,
) -> MetadataSaveBatchResult
where
    F: FnMut(MetadataSaveProgress),
{
    let total = items.len();
    let mut outcomes = Vec::with_capacity(total);

    let mut children = Vec::with_capacity(total);
    for (index, item) in items.iter().enumerate() {
        let file_path = item.path.to_string_lossy().into_owned();
        let (status, stage, rewrite, message) = if cancellation.is_cancelled() {
            (
                ProcessResultStatus::Cancelled,
                EventStage::Cancelled,
                None,
                format!(
                    "{} {}/{}",
                    METADATA_SAVE_CANCELLED_MESSAGE,
                    index + 1,
                    total
                ),
            )
        } else {
            let name = sanitize_path_str_for_display(&file_path);
            emit_progress(MetadataSaveProgress {
                input_index: index,
                file_path: file_path.clone(),
                stage: EventStage::Writing,
                percentage: 0.0,
                message: format!("Saving metadata {}/{}: {}", index + 1, total, name),
            });
            let path = file_path.clone();
            let patch = item.patch.clone();
            #[expect(clippy::disallowed_methods, reason = "joined before moving to the next file")]
            let written = tokio::task::spawn_blocking(move || writer(&path, patch))
                .await
                .unwrap_or_else(|error| {
                    log::error!("Metadata worker stopped for {name}: {error}");
                    Err(AppError::General(format!(
                        "Saving {name} stopped unexpectedly. The file may have changed. Check its tags before retrying."
                    )))
                });
            match written {
                Ok(rewrite) => (
                    ProcessResultStatus::Success,
                    EventStage::Completed,
                    rewrite,
                    format!("Saved metadata: {name}"),
                ),
                Err(error) => {
                    let reason = AppErrorEnvelope::from(error).message;
                    log::error!("Failed metadata save: {name}: {reason}");
                    (
                        ProcessResultStatus::Failed,
                        EventStage::Failed,
                        None,
                        reason,
                    )
                }
            }
        };
        emit_progress(MetadataSaveProgress {
            input_index: index,
            file_path,
            stage,
            percentage: if status == ProcessResultStatus::Cancelled {
                0.0
            } else {
                100.0
            },
            message: message.clone(),
        });
        children.push((index, status, message));
        outcomes.push(WriteOutcome {
            item: item.clone(),
            written: status == ProcessResultStatus::Success,
            rewrite,
        });
    }
    let summary = abb_media_pipeline::processing::summarize_result_statuses(
        children.iter().map(|(_, status, _)| *status),
    );
    MetadataSaveBatchResult {
        summary,
        outcomes,
        children,
    }
}

fn save_metadata_item(
    file_path: &str,
    metadata_patch: MetadataIntentPatch,
) -> Result<Option<Rewrite>> {
    let path = PathBuf::from(file_path);
    let validated_path = validate_input_audio_path(&path)?;
    let _file = abb_media_pipeline::output_artifact::lock_output_file(&validated_path);
    log::info!("Saving metadata to: {}", validated_path.display());

    let before = abb_media_pipeline::metadata::source_fingerprint(&validated_path)
        .inspect_err(|error| {
            log::warn!("Fingerprint before the metadata save unavailable: {error}")
        })
        .ok();
    abb_media_pipeline::metadata::save_metadata_intent(&validated_path, &metadata_patch)?;
    let after = std::fs::metadata(&validated_path)
        .and_then(|stat| {
            let fingerprint = abb_media_pipeline::metadata::source_fingerprint_from_metadata(&stat)
                .map_err(|error| std::io::Error::other(error.to_string()))?;
            Ok((fingerprint, stat.len()))
        })
        .inspect_err(|error| log::warn!("Fingerprint after the metadata save unavailable: {error}"))
        .ok();

    log::info!("Metadata saved to: {}", validated_path.display());
    Ok(before
        .zip(after)
        .map(|(before, (after, after_bytes))| Rewrite {
            before,
            after,
            after_bytes,
        }))
}

fn metadata_save_progress_event(progress: MetadataSaveProgress) -> ProgressEvent {
    ProgressEvent {
        stage: progress.stage,
        percentage: progress.percentage,
        message: progress.message,
        current_file: Some(progress.file_path),
        eta_seconds: None,
        job_id: None,
        input_index: Some(progress.input_index),
    }
}

#[cfg(test)]
#[path = "metadata_save_tests.rs"]
mod tests;
