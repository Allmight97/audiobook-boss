use std::hash::{Hash, Hasher};
use std::path::Path;
use std::time::Instant;

use crate::errors::{sanitize_path_for_display, Result};

fn version_label(version: u32) -> String {
    format!(
        "{}.{}.{}",
        version >> 16,
        (version >> 8) & 255,
        version & 255
    )
}

pub fn media_build_identity() -> String {
    let (codec, format) = abb_ffmpeg::library_versions();
    format!(
        "libavcodec={} libavformat={} {}",
        version_label(codec),
        version_label(format),
        crate::audio::codec_library_versions()
    )
}

pub(crate) fn artifact_id(path: &Path) -> String {
    let mut hash = std::collections::hash_map::DefaultHasher::new();
    path.hash(&mut hash);
    format!("{:016x}", hash.finish())
}

pub(crate) fn file_state(path: &Path) -> String {
    match std::fs::metadata(path) {
        Ok(metadata) => format!(
            "exists=true bytes={} is_file={}",
            metadata.len(),
            metadata.is_file()
        ),
        Err(error) => format!(
            "exists={} stat_error={:?} errno={:?}",
            if error.kind() == std::io::ErrorKind::NotFound {
                "false"
            } else {
                "unknown"
            },
            error.kind(),
            error.raw_os_error()
        ),
    }
}

pub(crate) struct Stage<'a> {
    name: &'a str,
    path: &'a Path,
    artifact: String,
    started: Instant,
}

impl<'a> Stage<'a> {
    pub(crate) fn start(name: &'a str, path: &'a Path) -> Self {
        let artifact = artifact_id(path);
        log::info!(
            "media_stage stage={name} status=start artifact={artifact} parent_artifact={} pid={} file={:?} {}",
            path.parent().map(artifact_id).unwrap_or_else(|| "none".into()),
            std::process::id(),
            sanitize_path_for_display(path),
            file_state(path)
        );
        Self {
            name,
            path,
            artifact,
            started: Instant::now(),
        }
    }

    pub(crate) fn finish<T>(self, result: Result<T>) -> Result<T> {
        self.finish_with(result, "")
    }

    pub(crate) fn finish_with<T>(self, result: Result<T>, extra_fields: &str) -> Result<T> {
        let Self {
            name,
            path,
            artifact,
            started,
        } = self;
        let extra = format_extra_fields(extra_fields);
        match &result {
            Ok(_) => log::info!(
                "media_stage stage={name} status=ok artifact={artifact} elapsed_ms={} {}{extra}",
                started.elapsed().as_millis(),
                file_state(path)
            ),
            Err(crate::errors::MediaError::Cancellation(_)) => log::info!(
                "media_stage stage={name} status=cancelled artifact={artifact} elapsed_ms={} {}{extra}",
                started.elapsed().as_millis(),
                file_state(path)
            ),
            Err(error) => log::error!(
                "media_stage stage={name} status=error artifact={artifact} elapsed_ms={} {} parent_state={:?}{extra} error={error}",
                started.elapsed().as_millis(),
                file_state(path),
                path.parent().map(file_state)
            ),
        }
        result
    }
}

fn format_extra_fields(extra_fields: &str) -> String {
    let trimmed = extra_fields.trim();
    if trimmed.is_empty() {
        String::new()
    } else {
        format!(" {trimmed}")
    }
}

pub(crate) fn stage<T>(
    name: &str,
    path: &Path,
    operation: impl FnOnce() -> Result<T>,
) -> Result<T> {
    let record = Stage::start(name, path);
    record.finish(operation())
}

pub(crate) fn stage_with<T>(
    name: &str,
    path: &Path,
    operation: impl FnOnce() -> Result<(T, String)>,
) -> Result<T> {
    let record = Stage::start(name, path);
    match operation() {
        Ok((value, fields)) => record.finish_with(Ok(value), &fields),
        Err(error) => record.finish_with(Err(error), ""),
    }
}
