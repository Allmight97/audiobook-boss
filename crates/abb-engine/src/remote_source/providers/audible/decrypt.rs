use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::sync::Arc;
use std::time::Duration;

use crate::remote_source::progress::{acquisition_progress, AcquisitionProgress, AcquisitionStage};
use abb_audible_core::{
    demuxer_options, file_matches_decrypt_kind, title_ref, AudibleDecryptionMaterial, DecryptKind,
    DemuxerOption,
};
use secrecy::ExposeSecret;
use tokio::task::JoinHandle;

use super::protected_file_probe::read_protected_file_facts;
use crate::engine_tasks::EngineTasks;
use crate::remote_source::cancellation::{ensure_not_cancelled, remote_acquisition_cancelled};
use crate::remote_source::scoped_output::{remove_logging_failure, StagedTempFile};
use crate::{AppError, Result};

const POLL_INTERVAL: Duration = Duration::from_millis(100);

pub(super) struct DecryptRequest<'a> {
    pub(super) input: &'a Path,
    pub(super) output: &'a Path,
    pub(super) material: &'a AudibleDecryptionMaterial,
    pub(super) job_id: &'a str,
    pub(super) title_id: &'a str,
    pub(super) tasks: &'a EngineTasks,
}

#[derive(Clone, Default)]
pub(super) struct CopyControl {
    stop: Arc<AtomicBool>,
    fraction_bits: Arc<AtomicU32>,
}

impl CopyControl {
    pub(super) fn request_stop(&self) {
        self.stop.store(true, Ordering::Relaxed);
    }

    fn stop_requested(&self) -> bool {
        self.stop.load(Ordering::Relaxed)
    }

    fn set_fraction(&self, fraction: f32) {
        self.fraction_bits
            .store(fraction.to_bits(), Ordering::Relaxed);
    }

    pub(super) fn fraction(&self) -> f32 {
        f32::from_bits(self.fraction_bits.load(Ordering::Relaxed))
    }
}

struct StopOnDrop(CopyControl);

impl Drop for StopOnDrop {
    fn drop(&mut self) {
        self.0.request_stop();
    }
}

struct CopyJob {
    job_id: String,
    title_ref: String,
    input: PathBuf,
    partial: PathBuf,
    kind: DecryptKind,
    options: Vec<DemuxerOption>,
    control: CopyControl,
}

pub(super) async fn decrypt_download(
    request: DecryptRequest<'_>,
    progress: &mut impl FnMut(AcquisitionProgress),
    is_cancelled: &impl Fn() -> bool,
) -> Result<PathBuf> {
    ensure_not_cancelled(is_cancelled)?;
    let staged = StagedTempFile::create(request.output)?;
    let control = CopyControl::default();
    let _stop_on_drop = StopOnDrop(control.clone());
    let job = CopyJob {
        job_id: request.job_id.to_string(),
        title_ref: title_ref(request.title_id),
        input: request.input.to_path_buf(),
        partial: staged.partial_path().to_path_buf(),
        kind: request.material.kind(),
        options: demuxer_options(request.material),
        control: control.clone(),
    };
    let worker = request.tasks.spawn_blocking(move || copy_decrypted(job));
    await_copy(worker, &control, progress, is_cancelled).await?;
    staged.rename_and_commit(is_cancelled).await?;
    Ok(request.output.to_path_buf())
}

async fn await_copy(
    mut worker: JoinHandle<Result<()>>,
    control: &CopyControl,
    progress: &mut impl FnMut(AcquisitionProgress),
    is_cancelled: &impl Fn() -> bool,
) -> Result<()> {
    let mut ticker = tokio::time::interval(POLL_INTERVAL);
    ticker.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Skip);
    let mut reported = 0.0_f32;
    loop {
        tokio::select! {
            biased;
            _ = ticker.tick() => {
                if is_cancelled() {
                    control.request_stop();
                    if let Err(error) = (&mut worker).await {
                        log::warn!("remote_source audible stage=decrypt_stop_join_failed: {error}");
                    }
                    return Err(remote_acquisition_cancelled());
                }
                let fraction = control.fraction();
                if fraction > reported {
                    reported = fraction;
                    progress(acquisition_progress(
                        AcquisitionStage::Decryption,
                        Some(fraction),
                        None,
                        None,
                    ));
                }
            }
            joined = &mut worker => return joined.map_err(copy_task_failure)?,
        }
    }
}

fn copy_task_failure(error: tokio::task::JoinError) -> AppError {
    AppError::General(format!("Audible decrypt task failed: {error}"))
}

fn decrypt_failure(step: &str, error: impl std::fmt::Display) -> AppError {
    AppError::General(format!("Audible decrypt failed while {step}: {error}"))
}

fn copy_decrypted(job: CopyJob) -> Result<()> {
    refuse_lane_mismatch(&job)?;
    stream_copy(&job.input, &job.partial, &job.options, &job.control)?;
    confirm_decodes_as_audio(&job)
}

fn without_file_name(message: &str, path: &Path) -> String {
    match path.file_name().and_then(|name| name.to_str()) {
        Some(name) if !name.is_empty() => message.replace(name, "<partial>"),
        _ => message.to_string(),
    }
}

fn confirm_decodes_as_audio(job: &CopyJob) -> Result<()> {
    let Err(rejection) = abb_media_pipeline::audio::probe_builtin_audio_decoder(&job.partial)
    else {
        return Ok(());
    };
    log::warn!(
        "remote_source audible stage=decrypt_output_rejected job_id={} title_ref={} error={}",
        job.job_id,
        job.title_ref,
        without_file_name(&rejection.to_string(), &job.partial)
    );
    remove_logging_failure(&job.partial);
    Err(AppError::General(
        "Audible decrypt did not produce decodable audio. Provider-private details were withheld from UI and logs."
            .to_string(),
    ))
}

pub(super) fn stream_copy(
    input: &Path,
    partial: &Path,
    options: &[DemuxerOption],
    control: &CopyControl,
) -> Result<()> {
    let result = write_copy(input, partial, options, control).and_then(|()| {
        if control.stop_requested() {
            Err(remote_acquisition_cancelled())
        } else {
            Ok(())
        }
    });
    if result.is_err() {
        remove_logging_failure(partial);
    }
    result
}

fn write_copy(
    input: &Path,
    partial: &Path,
    options: &[DemuxerOption],
    control: &CopyControl,
) -> Result<()> {
    let raw_options: Vec<(&str, &str)> = options
        .iter()
        .map(|option| (option.name, option.value.expose_secret()))
        .collect();
    abb_media_pipeline::audio::stream_copy_to_mp4(
        input,
        partial,
        &raw_options,
        || control.stop_requested(),
        |fraction| control.set_fraction(fraction),
    )
    .map_err(|error| match error {
        abb_media_pipeline::MediaError::Cancellation(_) => remote_acquisition_cancelled(),
        abb_media_pipeline::MediaError::General(message) => {
            AppError::General(format!("Audible decrypt failed while {message}"))
        }
        other @ (abb_media_pipeline::MediaError::FileValidation(_)
        | abb_media_pipeline::MediaError::InvalidInput(_)
        | abb_media_pipeline::MediaError::Io(_)
        | abb_media_pipeline::MediaError::Ffmpeg(_)
        | abb_media_pipeline::MediaError::TempDirectoryCreation(_)
        | abb_media_pipeline::MediaError::ResourceCleanup(_)
        | abb_media_pipeline::MediaError::ImageProcessing(_)) => {
            AppError::General(format!("Audible decrypt failed: {other}"))
        }
    })
}

fn refuse_lane_mismatch(job: &CopyJob) -> Result<()> {
    let facts = read_protected_file_facts(&job.input)
        .map_err(|error| decrypt_failure("reading the download's format", error))?;
    log::info!(
        "remote_source audible stage=protected_file_facts job_id={} title_ref={} lane={:?} major_brand={:?} compatible_brands={:?} drm_boxes={:?}",
        job.job_id,
        job.title_ref,
        job.kind,
        facts.major_brand,
        facts.compatible_brands,
        facts.drm_boxes
    );
    if file_matches_decrypt_kind(&facts, job.kind) {
        return Ok(());
    }
    log::warn!(
        "remote_source audible stage=decrypt_lane_mismatch job_id={} title_ref={} lane={:?}",
        job.job_id,
        job.title_ref,
        job.kind
    );
    Err(AppError::General(format!(
        "Audible decrypt refused the download: its format does not match the {:?} license.",
        job.kind
    )))
}

#[cfg(test)]
#[path = "decrypt_tests.rs"]
mod tests;
