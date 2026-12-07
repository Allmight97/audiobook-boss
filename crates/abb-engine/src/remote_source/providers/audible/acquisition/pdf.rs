use std::path::Path;

use abb_audible_core::{title_ref, TitleNamingFacts};
use abb_remote_source_core::{AcquisitionProgress, AcquisitionStage, JsSafeU64};

use super::super::auth::Auth;
use super::super::diagnostics::AudibleAcquisitionError;
use super::super::http::AudibleApi;
use super::super::license::lookup_naming_facts;
use super::super::supplemental_pdf::{
    download_supplemental_pdf, log_supplemental_pdf_failed, supplemental_pdf_failure_message,
    PdfFailure, SupplementalPdfFailure, SupplementalPdfRequest,
};
use super::{ensure_not_cancelled, title_progress, TitleProgressContext};
use crate::remote_source::cancellation::remote_acquisition_cancelled;
use crate::remote_source::job_state::AcquisitionOutcome;
use crate::remote_source::{
    staging, PdfTitle, RemoteAcquisitionFailureKind, RemoteSourceDiagnostic,
};
use crate::Result;

const DOWNLOAD_MESSAGE: &str = "Downloading the Supplemental PDF.";
const NO_TITLE: &str = "Audible did not report this title's name, so ABB cannot name its folder. The Supplemental PDF was not saved.";
const DOWNLOAD_SHARE: f32 = 95.0;

pub(super) async fn acquire_pdf(
    auth: &Auth,
    title_id: &str,
    job_id: &str,
    job_dir: &Path,
    mut progress: impl FnMut(AcquisitionProgress),
    is_cancelled: impl Fn() -> bool,
) -> Result<AcquisitionOutcome> {
    ensure_not_cancelled(&is_cancelled)?;
    log::info!(
        "remote_source audible stage=pdf_save_start job_id={} title_ref={}",
        job_id,
        title_ref(title_id)
    );
    let api = AudibleApi::new(auth)?;
    let title = match lookup_pdf_title(&api, job_id, title_id, &is_cancelled).await? {
        Ok(title) => title,
        Err(refusal) => return Ok(AcquisitionOutcome::refused(refusal)),
    };
    progress(download_progress(title_id, JsSafeU64::default(), None));
    let item_dir = match staging::create_item_dir(job_dir, &uuid::Uuid::new_v4().to_string()) {
        Ok(item_dir) => item_dir,
        Err(error) => {
            return refusal(AudibleAcquisitionError::supplemental_pdf(error), title_id)
                .map(AcquisitionOutcome::refused)
        }
    };
    let request = SupplementalPdfRequest {
        auth,
        title_id,
        job_id,
        api_pdf_hint_present: true,
        job_dir: &item_dir,
    };
    let mut on_bytes = |bytes, total| progress(download_progress(title_id, bytes, total));
    match download_supplemental_pdf(request, &mut on_bytes, &is_cancelled).await {
        Ok((pdf, committed)) => {
            committed.permanent();
            Ok(AcquisitionOutcome::pdf(pdf, title))
        }
        Err(failure) if failure.category == PdfFailure::Cancelled => {
            Err(remote_acquisition_cancelled())
        }
        Err(failure) => {
            log_supplemental_pdf_failed(job_id, title_id, failure);
            Ok(AcquisitionOutcome::refused(download_failure(
                title_id, failure,
            )))
        }
    }
}

async fn lookup_pdf_title(
    api: &AudibleApi,
    job_id: &str,
    title_id: &str,
    is_cancelled: &impl Fn() -> bool,
) -> Result<std::result::Result<PdfTitle, RemoteSourceDiagnostic>> {
    let facts = match lookup_naming_facts(api, job_id, title_id, is_cancelled).await {
        Ok(facts) => facts,
        Err(error) => return refusal(AudibleAcquisitionError::request(error), title_id).map(Err),
    };
    Ok(pdf_title(facts).ok_or_else(|| pdf_failure(title_id, NO_TITLE.into())))
}

fn download_failure(title_id: &str, failure: SupplementalPdfFailure) -> RemoteSourceDiagnostic {
    let kind = if failure.category == PdfFailure::SignIn {
        RemoteAcquisitionFailureKind::AuthRequired
    } else {
        RemoteAcquisitionFailureKind::SupplementalPdfFailed
    };
    RemoteSourceDiagnostic {
        kind,
        title_id: Some(title_id.to_string()),
        message: format!(
            "{} The Supplemental PDF was not saved.",
            supplemental_pdf_failure_message(failure)
        ),
    }
}

fn pdf_failure(title_id: &str, message: String) -> RemoteSourceDiagnostic {
    RemoteSourceDiagnostic {
        kind: RemoteAcquisitionFailureKind::SupplementalPdfFailed,
        title_id: Some(title_id.to_string()),
        message,
    }
}

fn refusal(error: AudibleAcquisitionError, title_id: &str) -> Result<RemoteSourceDiagnostic> {
    if error.is_cancellation() {
        return Err(error.into_app_error());
    }
    Ok(error.into_diagnostic(Some(title_id.to_string())))
}

fn download_progress(
    title_id: &str,
    bytes: JsSafeU64,
    total: Option<JsSafeU64>,
) -> AcquisitionProgress {
    let mut progress = title_progress(
        TitleProgressContext {
            title_id,
            item_index: 1,
            total_items: 1,
        },
        AcquisitionStage::Download,
        None,
        Some(bytes),
        total,
    );
    let fraction = total
        .map(JsSafeU64::get)
        .filter(|total| *total > 0)
        .map_or(0.0, |total| (bytes.get() as f32 / total as f32).min(1.0));
    progress.percentage = DOWNLOAD_SHARE * fraction;
    progress.message = DOWNLOAD_MESSAGE.to_string();
    progress
}

fn pdf_title(facts: TitleNamingFacts) -> Option<PdfTitle> {
    Some(PdfTitle {
        title: facts.title?,
        authors: facts.authors,
        series: facts.series,
        series_part: facts.series_part,
        release_date: facts.release_date,
    })
}

#[cfg(test)]
#[path = "pdf_tests.rs"]
mod tests;
