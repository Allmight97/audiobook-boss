use std::path::Path;

use abb_audible_core::{remote_materialized_filename_stem, DecryptKind};

pub(in crate::remote_source::providers::audible) fn staged_protected_source_path(
    job_dir: &Path,
    kind: DecryptKind,
) -> std::path::PathBuf {
    let extension = match kind {
        DecryptKind::Aax => "aax",
        DecryptKind::Aaxc => "aaxc",
    };
    job_dir.join(format!("source.{extension}"))
}

pub(in crate::remote_source::providers::audible) fn staged_materialized_path(
    job_dir: &Path,
    title_name: Option<&str>,
    title_id: &str,
) -> std::path::PathBuf {
    job_dir.join(format!(
        "{}.m4b",
        remote_materialized_filename_stem(title_name, title_id)
    ))
}

pub(in crate::remote_source::providers::audible) fn generated_staging_path(
    job_dir: &Path,
    extension: &str,
) -> std::path::PathBuf {
    job_dir.join(format!("{}.{}", uuid::Uuid::new_v4(), extension))
}
