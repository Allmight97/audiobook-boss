use std::path::{Path, PathBuf};

mod paths;
mod pdf;
mod progress;
mod supplemental;
mod validation;

use super::audio_download::download_audio;
use super::auth::Auth;
use super::diagnostics::AudibleAcquisitionError;
use super::http::AudibleApi;
use super::license::{license_decrypt_context_from_auth, lookup_title_details, request_license};
use super::license_plan::LicensePlan;
use super::materialization::materialize_protected_download;
use crate::engine_tasks::EngineTasks;
use crate::remote_source::job_state::{AcquisitionOutcome, TitlesOutcome};
use crate::remote_source::progress::{AcquisitionProgress, AcquisitionStage};
use crate::remote_source::scoped_output::ProvisionalCommittedFile;
use crate::remote_source::staging;
use crate::remote_source::types::AcquisitionWork;
use crate::remote_source::{
    AcquisitionPlan, MaterializedSourceFile, RemoteAcquisitionFailureKind, RemoteSourceDiagnostic,
    SupplementalAsset,
};
use crate::Result;
use abb_audible_core::{title_ref, AudibleLicenseDecryptContext};
use tokio::sync::mpsc;

pub(super) enum AcquiredTitle {
    Ready {
        file: MaterializedSourceFile,
        assets: Vec<SupplementalAsset>,
        diagnostics: Vec<RemoteSourceDiagnostic>,
    },
    Refused(RemoteSourceDiagnostic),
}

use progress::Screen;
use supplemental::{Companion, SupplementalPdfAcquisitionRequest};

type AudibleAcquisitionResult<T> = std::result::Result<T, AudibleAcquisitionError>;

pub(in crate::remote_source::providers::audible) use paths::{
    generated_staging_path, staged_materialized_path, staged_protected_source_path,
};
pub(in crate::remote_source::providers::audible) use progress::{
    title_progress, with_title_progress, TitleProgressContext,
};

struct TitleAcquisitionRequest<'a> {
    title_id: &'a str,
    include_pdf: bool,
    job_id: &'a str,
    job_dir: &'a Path,
    license_decrypt_context: Option<&'a AudibleLicenseDecryptContext>,
    progress_context: TitleProgressContext<'a>,
}

enum TitleDownload {
    Refused(RemoteSourceDiagnostic),
    Staged(Box<StagedTitle>),
}

struct StagedTitle {
    item_dir: PathBuf,
    title_name: Option<String>,
    audio: ProvisionalCommittedFile,
    plan: LicensePlan,
    companion: Companion,
}

#[derive(Clone, Copy)]
pub(in crate::remote_source::providers::audible) struct TitleAcquisitionCtx<'a> {
    pub(super) job_id: &'a str,
    pub(super) title_id: &'a str,
    pub(super) item_dir: &'a Path,
    pub(super) progress_context: TitleProgressContext<'a>,
}

pub(super) async fn acquire(
    auth: Auth,
    work: &AcquisitionWork,
    job_id: &str,
    job_dir: &Path,
    tasks: &EngineTasks,
    progress: impl FnMut(AcquisitionProgress),
    is_cancelled: impl Fn() -> bool,
) -> Result<AcquisitionOutcome> {
    match work {
        AcquisitionWork::Titles(plan) => {
            ensure_not_cancelled(&is_cancelled)?;
            let api = AudibleApi::new(&auth)?;
            let job = TitlesJob {
                auth: &auth,
                plan,
                job_id,
                job_dir,
                tasks,
            };
            acquire_titles(&api, job, progress, is_cancelled)
                .await
                .map(Into::into)
        }
        AcquisitionWork::Pdf { title_id } => {
            pdf::acquire_pdf(&auth, title_id, job_id, job_dir, progress, is_cancelled).await
        }
    }
}

struct TitlesJob<'a> {
    auth: &'a Auth,
    plan: &'a AcquisitionPlan,
    job_id: &'a str,
    job_dir: &'a Path,
    tasks: &'a EngineTasks,
}

impl TitlesJob<'_> {
    fn progress_context(&self, index: usize) -> TitleProgressContext<'_> {
        let selections = &self.plan.selections;
        TitleProgressContext {
            title_id: &selections[index].title_id,
            item_index: u32::try_from(index + 1).unwrap_or(u32::MAX),
            total_items: u32::try_from(selections.len()).unwrap_or(u32::MAX),
        }
    }
}

type DownloadedTitle = (usize, AudibleAcquisitionResult<TitleDownload>);

async fn acquire_titles(
    api: &AudibleApi,
    job: TitlesJob<'_>,
    progress: impl FnMut(AcquisitionProgress),
    is_cancelled: impl Fn() -> bool,
) -> Result<TitlesOutcome> {
    let screen = Screen::new(progress);
    let (downloaded, waiting) = mpsc::channel(1);
    let (downloads, titles) = tokio::join!(
        download_in_turn(api, &job, downloaded, &screen, &is_cancelled),
        unlock_as_they_arrive(&job, waiting, &screen, &is_cancelled),
    );
    let titles = titles?;
    downloads?;
    Ok(titles)
}

async fn download_in_turn(
    api: &AudibleApi,
    job: &TitlesJob<'_>,
    downloaded: mpsc::Sender<DownloadedTitle>,
    screen: &Screen<impl FnMut(AcquisitionProgress)>,
    is_cancelled: &impl Fn() -> bool,
) -> Result<()> {
    let license_decrypt_context = license_decrypt_context_from_auth(job.auth);
    for (index, selection) in job.plan.selections.iter().enumerate() {
        let Some(room) = room_for_a_download(&downloaded, screen).await else {
            break;
        };
        ensure_not_cancelled(is_cancelled)?;
        let request = TitleAcquisitionRequest {
            title_id: &selection.title_id,
            include_pdf: selection.include_supplemental_pdf,
            job_id: job.job_id,
            job_dir: job.job_dir,
            license_decrypt_context: license_decrypt_context.as_ref(),
            progress_context: job.progress_context(index),
        };
        let mut show = |progress| screen.show_download(progress);
        let title = download_title(api, job.auth, request, &mut show, is_cancelled).await;
        room.send((index, title));
    }
    screen.nothing_downloads();
    Ok(())
}

async fn room_for_a_download<'a>(
    downloaded: &'a mpsc::Sender<DownloadedTitle>,
    screen: &Screen<impl FnMut(AcquisitionProgress)>,
) -> Option<mpsc::Permit<'a, DownloadedTitle>> {
    screen.nothing_downloads();
    downloaded.reserve().await.ok()
}

async fn unlock_as_they_arrive(
    job: &TitlesJob<'_>,
    mut waiting: mpsc::Receiver<DownloadedTitle>,
    screen: &Screen<impl FnMut(AcquisitionProgress)>,
    is_cancelled: &impl Fn() -> bool,
) -> Result<TitlesOutcome> {
    let mut outcome = TitlesOutcome::default();
    while let Some((index, title)) = waiting.recv().await {
        let progress_context = job.progress_context(index);
        let title = match title {
            Ok(download) => {
                let request = UnlockRequest {
                    job_id: job.job_id,
                    progress_context,
                    tasks: job.tasks,
                };
                let mut show = |progress| screen.show_when_nothing_downloads(progress);
                unlock_title(request, download, &mut show, is_cancelled).await
            }
            Err(error) => Err(error),
        };
        record_title_outcome(&mut outcome, job.job_id, progress_context.title_id, title)?;
    }
    Ok(outcome)
}

fn record_title_outcome(
    outcome: &mut TitlesOutcome,
    job_id: &str,
    title_id: &str,
    title: AudibleAcquisitionResult<AcquiredTitle>,
) -> Result<()> {
    match title {
        Ok(AcquiredTitle::Ready {
            file,
            assets,
            diagnostics,
        }) => {
            outcome.files.push(file);
            outcome.assets.extend(assets);
            outcome.diagnostics.extend(diagnostics);
        }
        Ok(AcquiredTitle::Refused(diagnostic)) => outcome.diagnostics.push(diagnostic),
        Err(error) => {
            if error.is_cancellation() {
                return Err(error.into_app_error());
            }
            let diagnostic = error.into_diagnostic(Some(title_id.to_string()));
            let names_the_file = diagnostic.kind == RemoteAcquisitionFailureKind::ValidationFailed;
            let logged = if names_the_file {
                "The downloaded audio could not be read."
            } else {
                &diagnostic.message
            };
            log::warn!(
                "remote_source audible stage=title_acquisition job_id={} title_ref={} kind={:?} action=failed message={}",
                job_id,
                title_ref(title_id),
                diagnostic.kind,
                logged
            );
            outcome.diagnostics.push(diagnostic);
        }
    }
    Ok(())
}

pub(in crate::remote_source::providers::audible) use crate::remote_source::cancellation::ensure_not_cancelled;

async fn download_title(
    api: &AudibleApi,
    auth: &Auth,
    request: TitleAcquisitionRequest<'_>,
    progress: &mut impl FnMut(AcquisitionProgress),
    is_cancelled: &impl Fn() -> bool,
) -> AudibleAcquisitionResult<TitleDownload> {
    AudibleAcquisitionError::ensure_not_cancelled(is_cancelled)?;
    let TitleAcquisitionRequest {
        title_id,
        include_pdf,
        job_id,
        job_dir,
        license_decrypt_context,
        progress_context,
    } = request;
    let item_id = uuid::Uuid::new_v4().to_string();
    let item_dir = staging::create_item_dir(job_dir, &item_id)
        .map_err(AudibleAcquisitionError::materialization)?;
    let ctx = TitleAcquisitionCtx {
        job_id,
        title_id,
        item_dir: &item_dir,
        progress_context,
    };
    log::info!(
        "remote_source audible stage=title_start job_id={} title_ref={} include_pdf={}",
        job_id,
        title_ref(title_id),
        include_pdf
    );
    progress(title_progress(
        progress_context,
        AcquisitionStage::License,
        Some(0.05),
        None,
        None,
    ));
    let title_details = lookup_title_details(api, ctx, include_pdf, is_cancelled)
        .await
        .map_err(AudibleAcquisitionError::request)?;
    let title_name = title_details.title.as_deref();
    let license = request_license(api, ctx, license_decrypt_context, progress, is_cancelled)
        .await
        .map_err(AudibleAcquisitionError::request)?;
    let (url, downloaded_path) = match &license.plan {
        LicensePlan::Refused { kind, message } => {
            let refusal = refusal(title_id, kind.clone(), message.clone());
            return Ok(TitleDownload::Refused(refusal));
        }
        LicensePlan::ImportReady { url } => (
            url,
            staged_materialized_path(&item_dir, title_name, title_id),
        ),
        LicensePlan::Decrypt { url, kind, .. } => {
            (url, staged_protected_source_path(&item_dir, *kind))
        }
    };
    download_audio(url, &downloaded_path, ctx, progress, is_cancelled)
        .await
        .map_err(AudibleAcquisitionError::download)?;
    let audio = ProvisionalCommittedFile::new(downloaded_path);
    let request = SupplementalPdfAcquisitionRequest {
        auth,
        include_pdf,
        api_pdf_hint_present: supplemental::hint_present_for_acquisition(
            include_pdf,
            &title_details,
            &license,
        ),
        ctx,
    };
    let title_name = title_details.title;
    let staged = stage_with_companion(audio, title_name, license.plan, request, is_cancelled);
    Ok(TitleDownload::Staged(Box::new(staged.await?)))
}

async fn stage_with_companion(
    audio: ProvisionalCommittedFile,
    title_name: Option<String>,
    plan: LicensePlan,
    request: SupplementalPdfAcquisitionRequest<'_>,
    is_cancelled: &impl Fn() -> bool,
) -> AudibleAcquisitionResult<StagedTitle> {
    let item_dir = request.ctx.item_dir.to_path_buf();
    let companion = supplemental::download_if_requested(request, is_cancelled).await?;
    Ok(StagedTitle {
        item_dir,
        title_name,
        audio,
        plan,
        companion,
    })
}

struct UnlockRequest<'a> {
    job_id: &'a str,
    progress_context: TitleProgressContext<'a>,
    tasks: &'a EngineTasks,
}

async fn unlock_title(
    request: UnlockRequest<'_>,
    download: TitleDownload,
    progress: &mut impl FnMut(AcquisitionProgress),
    is_cancelled: &impl Fn() -> bool,
) -> AudibleAcquisitionResult<AcquiredTitle> {
    let staged = match download {
        TitleDownload::Refused(diagnostic) => return Ok(AcquiredTitle::Refused(diagnostic)),
        TitleDownload::Staged(staged) => *staged,
    };
    AudibleAcquisitionError::ensure_not_cancelled(is_cancelled)?;
    let UnlockRequest {
        job_id,
        progress_context,
        tasks,
    } = request;
    let title_name = staged.title_name.as_deref();
    let ctx = TitleAcquisitionCtx {
        job_id,
        title_id: progress_context.title_id,
        item_dir: &staged.item_dir,
        progress_context,
    };
    progress(title_progress(
        progress_context,
        AcquisitionStage::Validation,
        Some(0.1),
        None,
        None,
    ));
    let (audio, purge_diagnostic) = match &staged.plan {
        LicensePlan::Decrypt { material, .. } => {
            let unlocked = materialize_protected_download(
                staged.audio.path(),
                title_name,
                material,
                ctx,
                tasks,
                progress,
                is_cancelled,
            )
            .await
            .map_err(AudibleAcquisitionError::materialization)?;
            let audio = ProvisionalCommittedFile::new(unlocked.path);
            (audio, unlocked.purge_diagnostic)
        }
        LicensePlan::ImportReady { .. } | LicensePlan::Refused { .. } => (staged.audio, None),
    };
    let file = validation::validate_materialized_audio(audio.path(), ctx, progress)
        .await
        .map_err(AudibleAcquisitionError::validation)?;
    AudibleAcquisitionError::ensure_not_cancelled(is_cancelled)?;
    audio.permanent();
    let (assets, mut diagnostics) = staged.companion.keep_with(&file, title_name);
    diagnostics.extend(purge_diagnostic);
    Ok(AcquiredTitle::Ready {
        file,
        assets,
        diagnostics,
    })
}

fn refusal(
    title_id: &str,
    kind: RemoteAcquisitionFailureKind,
    message: String,
) -> RemoteSourceDiagnostic {
    RemoteSourceDiagnostic {
        kind,
        title_id: Some(title_id.to_string()),
        message,
    }
}

#[cfg(test)]
#[path = "acquisition_tests.rs"]
mod tests;

#[cfg(test)]
#[path = "integration_decrypt_tests.rs"]
mod integration_decrypt_tests;

#[cfg(test)]
#[path = "title_failure_tests.rs"]
mod title_failure_tests;

#[cfg(test)]
#[path = "decrypt_copy_failure_tests.rs"]
mod decrypt_copy_failure_tests;
