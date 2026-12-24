use super::types::{OutputCollision, OutputCollisionKind};
use crate::errors::{sanitize_path_for_display, MediaError, Result};
use abb_output_artifact_core::RenameOption;
use icu_normalizer::DecomposingNormalizer;
use std::collections::{HashMap, HashSet};
use std::ffi::OsStr;
use std::io::ErrorKind;
use std::path::{Path, PathBuf};

#[derive(Debug, Default, Clone)]
pub(crate) struct OutputCollisionCache {
    disk_entries_by_dir: HashMap<PathBuf, Vec<PathBuf>>,
    canonical_sources: HashMap<PathBuf, Option<PathBuf>>,
}

impl OutputCollisionCache {
    pub(crate) fn cache_source_paths(&mut self, source_paths: &[PathBuf]) {
        for source_path in source_paths {
            self.canonical_source(source_path);
        }
    }

    fn canonical_source(&mut self, source_path: &Path) -> Option<PathBuf> {
        if let Some(canonical) = self.canonical_sources.get(source_path) {
            return canonical.clone();
        }

        let canonical = source_path.canonicalize().map_or_else(
            |error| {
                log::warn!(
                    "output_plan source canonicalization failed path={} error={}",
                    sanitize_path_for_display(source_path),
                    error
                );
                None
            },
            Some,
        );
        self.canonical_sources
            .insert(source_path.to_path_buf(), canonical.clone());
        canonical
    }

    fn disk_entries_for_dir(&mut self, dir: &Path) -> Result<&[PathBuf]> {
        if !self.disk_entries_by_dir.contains_key(dir) {
            let entries = match std::fs::read_dir(dir) {
                Ok(read_dir) => read_dir
                    .map(|entry| {
                        entry.map(|value| value.path()).map_err(|error| {
                            log::warn!(
                                "output_plan directory entry inspection failed dir={} error={}",
                                sanitize_path_for_display(dir),
                                error
                            );
                            MediaError::FileValidation(format!(
                                "Failed to inspect output directory '{}'. See logs for details.",
                                sanitize_path_for_display(dir),
                            ))
                        })
                    })
                    .collect::<Result<Vec<_>>>()?,
                Err(error) if error.kind() == ErrorKind::NotFound => Vec::new(),
                Err(error) => {
                    log::warn!(
                        "output_plan directory inspection failed dir={} error={}",
                        sanitize_path_for_display(dir),
                        error
                    );
                    return Err(MediaError::FileValidation(format!(
                        "Failed to inspect output directory '{}'. See logs for details.",
                        sanitize_path_for_display(dir),
                    )));
                }
            };
            self.disk_entries_by_dir.insert(dir.to_path_buf(), entries);
        }

        Ok(self
            .disk_entries_by_dir
            .get(dir)
            .expect("directory entries were cached")
            .as_slice())
    }
}

fn canonicalize_best_effort(path: &Path) -> Option<PathBuf> {
    if path.exists() {
        return path.canonicalize().map_or_else(
            |error| {
                log::warn!(
                    "output_plan candidate canonicalization failed path={} error={}",
                    sanitize_path_for_display(path),
                    error
                );
                None
            },
            Some,
        );
    }

    let mut pending = Vec::new();
    let mut current = path;
    while !current.exists() {
        let component = current.file_name()?.to_os_string();
        pending.push(component);
        current = current.parent()?;
    }

    let mut canonical = current.canonicalize().map_or_else(
        |error| {
            log::warn!(
                "output_plan parent canonicalization failed path={} error={}",
                sanitize_path_for_display(current),
                error
            );
            None
        },
        Some,
    )?;
    for component in pending.iter().rev() {
        canonical.push(component);
    }
    Some(canonical)
}

pub(super) fn name_as_file_systems_compare(name: &OsStr) -> String {
    let name = name.to_string_lossy();
    if name.is_ascii() {
        return name.to_ascii_lowercase();
    }
    let decomposer = DecomposingNormalizer::new_nfd();
    let folded: String = decomposer
        .normalize(&name)
        .chars()
        .flat_map(char::to_lowercase)
        .flat_map(full_case_fold)
        .collect();
    decomposer.normalize(&folded).into_owned()
}

fn full_case_fold(lowercase: char) -> impl Iterator<Item = char> {
    const DOTLESS_I: char = '\u{131}';
    let (kept, folded) = if lowercase == DOTLESS_I {
        (Some(lowercase), None)
    } else {
        (
            None,
            Some(lowercase.to_uppercase().flat_map(char::to_lowercase)),
        )
    };
    kept.into_iter().chain(folded.into_iter().flatten())
}

pub(crate) fn find_case_insensitive_claim_conflict(
    candidate: &Path,
    claimed: &HashSet<PathBuf>,
) -> Option<PathBuf> {
    let folded = name_as_file_systems_compare(candidate.as_os_str());
    claimed
        .iter()
        .find(|path| {
            path.as_path() != candidate && name_as_file_systems_compare(path.as_os_str()) == folded
        })
        .cloned()
}

pub(crate) fn path_entry_exists(path: &Path) -> Result<bool> {
    match std::fs::symlink_metadata(path) {
        Ok(_) => Ok(true),
        Err(error) if error.kind() == ErrorKind::NotFound => Ok(false),
        Err(error) => Err(MediaError::FileValidation(format!(
            "Failed to inspect output path '{}': {}",
            sanitize_path_for_display(path),
            error
        ))),
    }
}

fn find_disk_entry(candidate: &Path, cache: &mut OutputCollisionCache) -> Result<Option<PathBuf>> {
    let parent = candidate.parent().unwrap_or_else(|| Path::new("."));
    let candidate_name = candidate
        .file_name()
        .ok_or_else(|| MediaError::InvalidInput("Invalid output filename".to_string()))?;
    let folded_name = name_as_file_systems_compare(candidate_name);
    let entries = cache.disk_entries_for_dir(parent)?;

    if let Some(exact) = entries
        .iter()
        .find(|path| path.file_name() == Some(candidate_name))
    {
        return Ok(Some(exact.clone()));
    }
    Ok(entries
        .iter()
        .find(|path| {
            path.file_name()
                .is_some_and(|name| name_as_file_systems_compare(name) == folded_name)
        })
        .cloned())
}

fn detect_source_overlap(
    candidate: &Path,
    source_paths: &[PathBuf],
    cache: &mut OutputCollisionCache,
) -> Option<OutputCollision> {
    let candidate_canonical = canonicalize_best_effort(candidate);

    for source_path in source_paths {
        if source_path == candidate {
            return Some(OutputCollision {
                kind: OutputCollisionKind::SourceDestinationOverlap,
                conflicting_path: Some(source_path.clone()),
                detail: Some("Output path resolves to an input source file.".to_string()),
            });
        }

        if let Some(candidate_canonical) = candidate_canonical.as_ref() {
            if let Some(source_canonical) = cache.canonical_source(source_path) {
                if candidate_canonical == &source_canonical {
                    return Some(OutputCollision {
                        kind: OutputCollisionKind::CanonicalPathOverlap,
                        conflicting_path: Some(source_path.clone()),
                        detail: Some(
                            "Output path canonically resolves to an input source file.".to_string(),
                        ),
                    });
                }
            }
        }
    }

    None
}

pub(crate) fn detect_output_collision(
    candidate: &Path,
    claimed: &HashSet<PathBuf>,
    source_paths: &[PathBuf],
    cache: &mut OutputCollisionCache,
) -> Result<Option<OutputCollision>> {
    if let Some(overlap) = detect_source_overlap(candidate, source_paths, cache) {
        return Ok(Some(overlap));
    }

    if claimed.contains(candidate) {
        return Ok(Some(OutputCollision {
            kind: OutputCollisionKind::BatchDuplicate,
            conflicting_path: Some(candidate.to_path_buf()),
            detail: Some("Another output in this run already targets the same path.".to_string()),
        }));
    }

    if let Some(conflict) = find_case_insensitive_claim_conflict(candidate, claimed) {
        return Ok(Some(OutputCollision {
            kind: OutputCollisionKind::CaseInsensitiveMatch,
            conflicting_path: Some(conflict),
            detail: Some(
                "Another output in this run already targets the same path when compared case-insensitively."
                    .to_string(),
            ),
        }));
    }

    let exists = path_entry_exists(candidate)?;
    let on_disk = match find_disk_entry(candidate, cache)? {
        Some(entry) => entry,
        None if exists => candidate.to_path_buf(),
        None => return Ok(None),
    };
    if on_disk != candidate {
        if let Some(overlap) = detect_source_overlap(&on_disk, source_paths, cache) {
            return Ok(Some(overlap));
        }
    }

    let (kind, detail) = if exists {
        (
            OutputCollisionKind::ExistingFile,
            "An existing file already occupies the destination path.",
        )
    } else {
        (
            OutputCollisionKind::CaseInsensitiveMatch,
            "An existing file already occupies the destination path when compared case-insensitively.",
        )
    };
    Ok(Some(OutputCollision {
        kind,
        conflicting_path: Some(on_disk),
        detail: Some(detail.to_string()),
    }))
}

pub(crate) fn next_rename_candidate(
    requested_path: &Path,
    claimed: &HashSet<PathBuf>,
    source_paths: &[PathBuf],
    cache: &mut OutputCollisionCache,
) -> Result<RenameOption> {
    let parent = requested_path.parent().unwrap_or_else(|| Path::new("."));
    let stem = requested_path
        .file_stem()
        .map(|value| value.to_string_lossy())
        .ok_or_else(|| MediaError::InvalidInput("Invalid output filename".to_string()))?;
    let ext = requested_path
        .extension()
        .map(|value| value.to_string_lossy())
        .ok_or_else(|| MediaError::InvalidInput("Invalid output filename".to_string()))?;

    for idx in 1..=99 {
        let candidate = parent.join(format!("{stem}-{idx}.{ext}"));
        if !candidate
            .file_name()
            .is_some_and(abb_output_artifact_core::name_fits)
        {
            return Ok(RenameOption::TooLong);
        }
        if detect_output_collision(&candidate, claimed, source_paths, cache)?.is_none() {
            return Ok(RenameOption::Free(candidate));
        }
    }

    Ok(RenameOption::Exhausted)
}

#[cfg(test)]
#[path = "collision_tests.rs"]
mod tests;
