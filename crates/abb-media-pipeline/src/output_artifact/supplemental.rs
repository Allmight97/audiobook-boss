use super::collision::path_entry_exists;
use crate::errors::{sanitize_path_for_display, MediaError, Result};
use abb_media_core::{
    SupplementalPdfIdentity, SupplementalPdfIdentityBuilder, MAX_SUPPLEMENTAL_PDF_BYTES,
};
use std::io::Read;
use std::path::{Path, PathBuf};

const FILE_HASH_BUFFER_BYTES: usize = 64 * 1024;

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize, specta::Type)]
#[serde(rename_all = "camelCase")]
pub struct SupplementalProcessingAsset {
    pub path: PathBuf,
    pub file_name: String,
    #[specta(type = specta_typescript::Number)]
    pub size_bytes: u64,
    pub sha256: String,
}

pub struct SupplementalOutputAssetsCommitRequest<'a> {
    output_kind: super::OutputKind,
    final_audio_path: &'a Path,
    assets: Vec<SupplementalOutputAssetCommitRequest<'a>>,
}

pub struct SupplementalOutputAssetCommitRequest<'a> {
    source_path: &'a Path,
    destination: PathBuf,
    expected_identity: Option<ExpectedSupplementalPdfIdentity<'a>>,
}

struct ExpectedSupplementalPdfIdentity<'a> {
    size_bytes: u64,
    sha256: &'a str,
}

impl<'a> SupplementalOutputAssetCommitRequest<'a> {
    pub fn new(source_path: &'a Path, destination: PathBuf) -> Self {
        Self {
            source_path,
            destination,
            expected_identity: None,
        }
    }

    pub fn with_expected_identity(mut self, size_bytes: u64, sha256: &'a str) -> Self {
        self.expected_identity = Some(ExpectedSupplementalPdfIdentity { size_bytes, sha256 });
        self
    }
}

impl<'a> SupplementalOutputAssetsCommitRequest<'a> {
    pub(crate) fn new(output_kind: super::OutputKind, final_audio_path: &'a Path) -> Self {
        Self {
            output_kind,
            final_audio_path,
            assets: Vec::new(),
        }
    }

    pub(crate) fn with_asset(
        mut self,
        source_path: &'a Path,
        size_bytes: u64,
        sha256: &'a str,
    ) -> Self {
        self.assets.push(
            SupplementalOutputAssetCommitRequest::new(
                source_path,
                abb_output_artifact_core::supplemental_pdf_path(self.final_audio_path),
            )
            .with_expected_identity(size_bytes, sha256),
        );
        self
    }
}

fn next_available_supplemental_path(candidate: &Path) -> Result<PathBuf> {
    if !path_entry_exists(candidate)? {
        return Ok(candidate.to_path_buf());
    }

    let parent = candidate.parent().unwrap_or_else(|| Path::new("."));
    let stem = candidate
        .file_stem()
        .map(|value| value.to_string_lossy())
        .unwrap_or_else(|| "Supplemental PDF".into());

    for suffix in 2..=999 {
        let next = parent.join(format!("{stem} ({suffix}).pdf"));
        abb_output_artifact_core::check_output_name_lengths(&next)?;
        if !path_entry_exists(&next)? {
            return Ok(next);
        }
    }

    Err(MediaError::FileValidation(format!(
        "Could not find an available Supplemental PDF destination next to '{}'.",
        sanitize_path_for_display(candidate)
    )))
}

fn inspect_supplemental_pdf_source(source_path: &Path) -> Result<u64> {
    let metadata = std::fs::symlink_metadata(source_path).map_err(|error| {
        MediaError::FileValidation(format!(
            "Cannot inspect Supplemental PDF source '{}': {}",
            sanitize_path_for_display(source_path),
            error
        ))
    })?;
    if metadata.file_type().is_symlink() || !metadata.is_file() {
        return Err(MediaError::FileValidation(
            "Supplemental PDF source must be a regular file.".to_string(),
        ));
    }
    if metadata.len() > MAX_SUPPLEMENTAL_PDF_BYTES {
        return Err(MediaError::FileValidation(format!(
            "Supplemental PDF source exceeds the {} MiB size limit.",
            MAX_SUPPLEMENTAL_PDF_BYTES / (1024 * 1024)
        )));
    }
    Ok(metadata.len())
}

fn supplemental_pdf_identity_from_inspected_file(
    source_path: &Path,
    inspected_size: u64,
) -> Result<SupplementalPdfIdentity> {
    let mut file = std::fs::File::open(source_path).map_err(|error| {
        MediaError::FileValidation(format!(
            "Cannot read Supplemental PDF source '{}': {}",
            sanitize_path_for_display(source_path),
            error
        ))
    })?;
    let mut identity = SupplementalPdfIdentityBuilder::new();
    let mut buffer = [0_u8; FILE_HASH_BUFFER_BYTES];
    loop {
        let bytes_read = file.read(&mut buffer).map_err(|error| {
            MediaError::FileValidation(format!(
                "Cannot read Supplemental PDF source '{}': {}",
                sanitize_path_for_display(source_path),
                error
            ))
        })?;
        if bytes_read == 0 {
            break;
        }
        identity.update(&buffer[..bytes_read]);
        if identity.size_bytes() > inspected_size {
            return Err(MediaError::FileValidation(
                "Supplemental PDF source size changed before output commit.".to_string(),
            ));
        }
    }
    let identity = identity.finalize();
    if identity.size_bytes != inspected_size {
        return Err(MediaError::FileValidation(
            "Supplemental PDF source size changed before output commit.".to_string(),
        ));
    }
    Ok(identity)
}

fn inspect_and_verify_pdf(
    source_path: &Path,
    expected_identity: Option<&ExpectedSupplementalPdfIdentity<'_>>,
) -> Result<SupplementalPdfIdentity> {
    let inspected_size = inspect_supplemental_pdf_source(source_path)?;
    if source_path
        .extension()
        .and_then(|value| value.to_str())
        .map(|value| value.eq_ignore_ascii_case("pdf"))
        != Some(true)
    {
        return Err(MediaError::FileValidation(
            "Supplemental asset must have a .pdf extension.".to_string(),
        ));
    }

    if expected_identity.is_some_and(|expected| inspected_size != expected.size_bytes) {
        return Err(MediaError::FileValidation(
            "Supplemental PDF source size changed before output commit.".to_string(),
        ));
    }

    let identity = supplemental_pdf_identity_from_inspected_file(source_path, inspected_size)?;
    if !identity.has_pdf_magic {
        return Err(MediaError::FileValidation(
            "Supplemental asset did not pass PDF magic-byte validation.".to_string(),
        ));
    }
    if expected_identity.is_some_and(|expected| identity.sha256 != expected.sha256) {
        return Err(MediaError::FileValidation(
            "Supplemental PDF source hash changed before output commit.".to_string(),
        ));
    }

    Ok(identity)
}

pub(crate) fn inspect_supplemental_pdf(source_path: &Path) -> Result<SupplementalPdfIdentity> {
    inspect_and_verify_pdf(source_path, None)
}

fn ensure_pdf_source(request: &SupplementalOutputAssetCommitRequest<'_>) -> Result<()> {
    inspect_and_verify_pdf(request.source_path, request.expected_identity.as_ref())?;
    Ok(())
}

pub(crate) fn commit_supplemental_output_asset(
    request: SupplementalOutputAssetCommitRequest<'_>,
) -> Result<PathBuf> {
    ensure_pdf_source(&request)?;

    let requested = &request.destination;
    if let Some(parent) = requested.parent() {
        std::fs::create_dir_all(parent).map_err(|error| {
            MediaError::FileValidation(format!(
                "Cannot create Supplemental PDF output directory '{}': {}",
                sanitize_path_for_display(parent),
                error
            ))
        })?;
    }
    let _file = super::lock_output_file(requested);
    let destination = next_available_supplemental_path(requested)?;
    super::commit::publish_copy_without_replacing(request.source_path, &destination)?;

    let committed_bytes = std::fs::metadata(&destination)
        .map(|metadata| metadata.len())
        .unwrap_or(0);
    log::info!("supplemental_pdf_commit status=ok bytes={committed_bytes}");
    Ok(destination)
}

pub fn publish_supplemental_pdf(
    records: &super::OutputFolderRecords,
    output_root: &Path,
    request: SupplementalOutputAssetCommitRequest<'_>,
) -> Result<PathBuf> {
    let output = super::ResolvedOutputPlan {
        kind: super::OutputKind::Final,
        requested_path: request.destination.clone(),
        resolved_path: request.destination.clone(),
        rename: abb_output_artifact_core::RenameOption::Unneeded,
        choices: Default::default(),
        collision: None,
        action: super::PlannedOutputAction::Write,
    };
    let mut folders = super::ensure_output_parent_dirs(records, output_root, [&output])?;
    let published = commit_supplemental_output_asset(request)?;
    folders.release();
    Ok(published)
}

fn supplemental_commit_failure(final_audio_path: &Path, error: MediaError) -> MediaError {
    let detail = match error {
        MediaError::FileValidation(message) => message,
        other @ (MediaError::InvalidInput(_)
        | MediaError::Io(_)
        | MediaError::Ffmpeg(_)
        | MediaError::TempDirectoryCreation(_)
        | MediaError::ResourceCleanup(_)
        | MediaError::General(_)
        | MediaError::ImageProcessing(_)
        | MediaError::Cancellation(_)) => other.to_string(),
    };
    MediaError::FileValidation(format!(
        "Audiobook output '{}' was created, but one or more requested Supplemental PDFs could not be committed: {detail}",
        sanitize_path_for_display(final_audio_path)
    ))
}

pub fn commit_supplemental_output_assets_for_output(
    request: SupplementalOutputAssetsCommitRequest<'_>,
) -> Result<()> {
    if request.output_kind != super::OutputKind::Final {
        return Ok(());
    }

    for asset in request.assets {
        commit_supplemental_output_asset(asset)
            .map_err(|error| supplemental_commit_failure(request.final_audio_path, error))?;
    }

    Ok(())
}

#[cfg(test)]
#[path = "supplemental_tests.rs"]
mod tests;
