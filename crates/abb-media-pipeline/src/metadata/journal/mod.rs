mod codec;
mod planner;

#[cfg(test)]
mod crash_model_tests;

#[cfg(test)]
#[path = "journal_tests.rs"]
mod tests;

use self::codec::ParsedJournal;
use self::planner::{
    capture_from_store, classify_target, execute_rollback_ops, plan_rollback, JournalStore,
    TargetJournalMatch,
};
use super::mp4::writer::SurgicalPatch;
use super::validate_source_fingerprint;
use super::verify::verify_surgical_mp4;
use crate::diagnostics::artifact_id;
use crate::errors::{MediaError, Result};
use crate::file_replace::write_atomically;
use sha2::{Digest, Sha256};
use std::fs::{File, OpenOptions};
use std::io::{self, Read, Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

#[cfg(test)]
use self::codec::{encode_journal, parse_and_verify_journal, JournalAnchor, JournalExtent};

const FLOCK_WAIT_BUDGET: Duration = Duration::from_secs(2);
const FLOCK_POLL_STEP: Duration = Duration::from_millis(25);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum RecoveryOutcome {
    None,
    DiscardedCorrupt,
    SetAside,
    RolledBack,
}

impl JournalStore for File {
    fn file_len(&mut self) -> Result<u64> {
        Ok(self.metadata().map_err(MediaError::Io)?.len())
    }

    fn read_exact_at(&mut self, offset: u64, len: usize) -> Result<Vec<u8>> {
        if len == 0 {
            return Ok(Vec::new());
        }
        self.seek(SeekFrom::Start(offset)).map_err(MediaError::Io)?;
        let mut buf = vec![0u8; len];
        self.read_exact(&mut buf).map_err(MediaError::Io)?;
        Ok(buf)
    }

    fn write_all_at(&mut self, offset: u64, bytes: &[u8]) -> Result<()> {
        self.seek(SeekFrom::Start(offset)).map_err(MediaError::Io)?;
        self.write_all(bytes).map_err(MediaError::Io)?;
        Ok(())
    }

    fn set_len(&mut self, len: u64) -> Result<()> {
        File::set_len(self, len).map_err(MediaError::Io)
    }

    fn sync_all(&mut self) -> Result<()> {
        File::sync_all(self).map_err(MediaError::Io)
    }
}

pub(crate) fn journal_path_for(target: &Path) -> Result<PathBuf> {
    let parent = target
        .parent()
        .ok_or_else(|| MediaError::InvalidInput("Target path has no parent folder".to_string()))?;
    let name = target
        .file_name()
        .ok_or_else(|| MediaError::InvalidInput("Target path has no file name".to_string()))?;
    const HEX: &[u8; 16] = b"0123456789abcdef";
    let digest: [u8; 32] = Sha256::digest(name.as_encoded_bytes()).into();
    let mut hex = String::with_capacity(32);
    for &byte in &digest[..16] {
        hex.push(HEX[(byte >> 4) as usize] as char);
        hex.push(HEX[(byte & 0x0f) as usize] as char);
    }
    Ok(parent.join(format!(".abb_journal_{hex}.jrn")))
}

pub(crate) fn recover_if_present(target: &Path) -> Result<RecoveryOutcome> {
    let journal_path = journal_path_for(target)?;
    if !journal_path.exists() {
        return Ok(RecoveryOutcome::None);
    }

    match OpenOptions::new().read(true).write(true).open(target) {
        Ok(mut file) => recover_with_writable_target(&mut file, target, &journal_path),
        Err(open_err)
            if matches!(
                open_err.kind(),
                io::ErrorKind::PermissionDenied | io::ErrorKind::ReadOnlyFilesystem
            ) =>
        {
            recover_with_readonly_target(target, &journal_path, open_err)
        }
        Err(open_err) => Err(MediaError::Io(open_err)),
    }
}

fn recover_with_writable_target(
    file: &mut File,
    target: &Path,
    journal_path: &Path,
) -> Result<RecoveryOutcome> {
    #[cfg(unix)]
    let _locked =
        lock_exclusive_with_budget(file, target, true, FLOCK_WAIT_BUDGET, FLOCK_POLL_STEP)?;

    let bytes = match std::fs::read(journal_path) {
        Ok(bytes) => bytes,
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(RecoveryOutcome::None),
        Err(error) => return Err(MediaError::Io(error)),
    };

    let Some(parsed) = codec::parse_and_verify_journal(&bytes) else {
        log::warn!(
            "Discarding corrupt or truncated metadata journal for {}",
            artifact_id(target)
        );
        remove_journal_best_effort(journal_path);
        return Ok(RecoveryOutcome::DiscardedCorrupt);
    };

    let outcome = restore_locked(file, journal_path, &parsed)?;
    log_recovery_outcome(target, outcome);
    Ok(outcome)
}

fn recover_with_readonly_target(
    target: &Path,
    journal_path: &Path,
    open_err: io::Error,
) -> Result<RecoveryOutcome> {
    let mut file = File::open(target).map_err(MediaError::Io)?;
    #[cfg(unix)]
    let _locked =
        lock_exclusive_with_budget(&file, target, true, FLOCK_WAIT_BUDGET, FLOCK_POLL_STEP)?;

    let bytes = match std::fs::read(journal_path) {
        Ok(bytes) => bytes,
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(RecoveryOutcome::None),
        Err(error) => return Err(MediaError::Io(error)),
    };

    let Some(parsed) = codec::parse_and_verify_journal(&bytes) else {
        log::warn!(
            "Discarding corrupt or truncated metadata journal for {}",
            artifact_id(target)
        );
        remove_journal_best_effort(journal_path);
        return Ok(RecoveryOutcome::DiscardedCorrupt);
    };

    if classify_target(&mut file, &parsed)? == TargetJournalMatch::Mismatch {
        set_journal_aside(journal_path)?;
        log_recovery_outcome(target, RecoveryOutcome::SetAside);
        return Ok(RecoveryOutcome::SetAside);
    }

    Err(MediaError::Io(open_err))
}

fn log_recovery_outcome(target: &Path, outcome: RecoveryOutcome) {
    match outcome {
        RecoveryOutcome::RolledBack => log::warn!(
            "Rolled back interrupted metadata write for {} from journal",
            artifact_id(target)
        ),
        RecoveryOutcome::SetAside => log::warn!(
            "Set aside a metadata journal that does not match {}; the file is unchanged",
            artifact_id(target)
        ),
        RecoveryOutcome::None | RecoveryOutcome::DiscardedCorrupt => {}
    }
}

#[cfg(unix)]
pub(crate) fn is_flock_unsupported(errno: rustix::io::Errno) -> bool {
    errno == rustix::io::Errno::OPNOTSUPP
        || errno == rustix::io::Errno::NOTSUP
        || errno == rustix::io::Errno::NOLCK
        || errno == rustix::io::Errno::NOSYS
}

#[cfg(unix)]
fn lock_exclusive_with_budget(
    file: &File,
    target: &Path,
    allow_unsupported_fallback: bool,
    max_wait: Duration,
    step: Duration,
) -> Result<bool> {
    let deadline = Instant::now() + max_wait;
    loop {
        match rustix::fs::flock(file, rustix::fs::FlockOperation::NonBlockingLockExclusive) {
            Ok(()) => return Ok(true),
            Err(errno) if allow_unsupported_fallback && is_flock_unsupported(errno) => {
                log::info!(
                    "journaled_patch flock unsupported errno={} artifact={}; falling back to data_copy",
                    errno.raw_os_error(),
                    artifact_id(target)
                );
                return Ok(false);
            }
            Err(errno)
                if errno == rustix::io::Errno::WOULDBLOCK || errno == rustix::io::Errno::AGAIN =>
            {
                if Instant::now() >= deadline {
                    return Err(MediaError::FileValidation(format!(
                        "Timed out waiting for exclusive file lock on '{}'",
                        crate::errors::sanitize_path_for_display(target)
                    )));
                }
                std::thread::sleep(step);
            }
            Err(errno) => return Err(MediaError::Io(io::Error::from(errno))),
        }
    }
}

pub(crate) fn try_lock_for_patch(target: &Path) -> Result<Option<File>> {
    let file = OpenOptions::new()
        .read(true)
        .write(true)
        .open(target)
        .map_err(MediaError::Io)?;
    if !is_single_link(&file).map_err(MediaError::Io)? {
        return Ok(None);
    }
    #[cfg(unix)]
    if !lock_exclusive_with_budget(&file, target, true, FLOCK_WAIT_BUDGET, FLOCK_POLL_STEP)? {
        return Ok(None);
    }
    Ok(Some(file))
}

pub(crate) fn is_single_link(file: &File) -> io::Result<bool> {
    #[cfg(unix)]
    {
        use std::os::unix::fs::MetadataExt;
        Ok(file.metadata()?.nlink() == 1)
    }
    #[cfg(not(unix))]
    {
        let _ = file;
        Ok(true)
    }
}

#[cfg(test)]
pub(crate) fn apply_journaled_patch(
    target: &Path,
    patch: &SurgicalPatch,
    expected_fingerprint: &str,
    before_commit: impl FnOnce(),
) -> Result<()> {
    apply_journaled_patch_with_hooks(
        target,
        patch,
        expected_fingerprint,
        before_commit,
        || Ok(()),
    )
}

pub(crate) fn apply_journaled_patch_locked(
    file: File,
    target: &Path,
    patch: &SurgicalPatch,
    expected_fingerprint: &str,
    before_commit: impl FnOnce(),
) -> Result<()> {
    apply_journaled_patch_locked_with_hooks(
        file,
        target,
        patch,
        expected_fingerprint,
        before_commit,
        || Ok(()),
    )
}

#[cfg(test)]
pub(crate) fn apply_journaled_patch_with_hooks(
    target: &Path,
    patch: &SurgicalPatch,
    expected_fingerprint: &str,
    before_commit: impl FnOnce(),
    after_writes_before_verify: impl FnOnce() -> Result<()>,
) -> Result<()> {
    ensure_edits_disjoint_from_mdat(patch)?;
    let file = OpenOptions::new()
        .read(true)
        .write(true)
        .open(target)
        .map_err(MediaError::Io)?;
    if !is_single_link(&file).map_err(MediaError::Io)? {
        return Err(MediaError::FileValidation(
            "Refusing in-place journaled patch on multi-link file".to_string(),
        ));
    }
    #[cfg(unix)]
    lock_exclusive_with_budget(&file, target, false, FLOCK_WAIT_BUDGET, FLOCK_POLL_STEP)?;

    apply_journaled_patch_locked_with_hooks(
        file,
        target,
        patch,
        expected_fingerprint,
        before_commit,
        after_writes_before_verify,
    )
}

fn apply_journaled_patch_locked_with_hooks(
    mut file: File,
    target: &Path,
    patch: &SurgicalPatch,
    expected_fingerprint: &str,
    before_commit: impl FnOnce(),
    after_writes_before_verify: impl FnOnce() -> Result<()>,
) -> Result<()> {
    ensure_edits_disjoint_from_mdat(patch)?;
    let journal_path = journal_path_for(target)?;

    let initial_stat = file.metadata().map_err(MediaError::Io)?;
    validate_source_fingerprint(&initial_stat, expected_fingerprint)?;
    let original_file_len = initial_stat.len();
    let (parsed, journal_bytes) = capture_from_store(&mut file, original_file_len, patch)?;

    write_atomically(&journal_path, &journal_bytes).map_err(MediaError::Io)?;
    if let Err(error) = sync_parent_dir_strict(&journal_path) {
        remove_journal_best_effort(&journal_path);
        return Err(error);
    }

    before_commit();
    let rechecked_stat = std::fs::metadata(target).map_err(MediaError::Io)?;
    if let Err(error) = validate_source_fingerprint(&rechecked_stat, expected_fingerprint) {
        remove_journal_best_effort(&journal_path);
        return Err(error);
    }

    let apply_result = crate::diagnostics::stage_with("metadata_mp4_tags", target, || {
        let write_result = apply_edits_and_sync(
            &mut file,
            original_file_len,
            patch,
            after_writes_before_verify,
        );
        let fields = format!(
            "layout_before={} layout_after={} mdat_shifted=false close_ms={} bytes_written={}",
            patch.layout_before,
            patch.layout_after,
            write_result.as_ref().copied().unwrap_or(0),
            patch.bytes_written
        );
        write_result.map(|_| ((), fields))
    });

    if let Err(error) = apply_result {
        return rollback_and_fail(file, &journal_path, target, &parsed, error);
    }

    let verify_result = crate::diagnostics::stage_with("metadata_verify_audio", target, || {
        let bytes_read = verify_surgical_mp4(target, &patch.mdat_ranges)?;
        Ok(((), format!("mode=structural bytes_read={bytes_read}")))
    });

    if let Err(error) = verify_result {
        return rollback_and_fail(file, &journal_path, target, &parsed, error);
    }

    crate::diagnostics::stage_with("metadata_replace", target, || {
        std::fs::remove_file(&journal_path).map_err(MediaError::Io)?;
        sync_parent_dir_best_effort(&journal_path);
        drop(file);
        Ok(((), "sync_ms=0 chmod_ms=0 rename_ms=0".to_string()))
    })
}

fn ensure_edits_disjoint_from_mdat(patch: &SurgicalPatch) -> Result<()> {
    for edit in &patch.edits {
        let edit_start = edit.offset;
        let edit_end = edit
            .offset
            .checked_add(edit.data.len() as u64)
            .ok_or_else(|| {
                MediaError::General("Surgical patch edit offset overflow".to_string())
            })?;
        for &(mdat_start, mdat_end) in &patch.mdat_ranges {
            if edit_start < mdat_end && edit_end > mdat_start {
                return Err(MediaError::FileValidation(format!(
                    "Refusing surgical MP4 write overlapping mdat [{mdat_start}..{mdat_end})"
                )));
            }
        }
    }
    Ok(())
}

fn apply_edits_and_sync(
    file: &mut File,
    original_file_len: u64,
    patch: &SurgicalPatch,
    after_writes_before_verify: impl FnOnce() -> Result<()>,
) -> Result<u128> {
    for edit in &patch.edits {
        file.write_all_at(edit.offset, &edit.data)?;
    }
    if patch.final_len != original_file_len {
        file.set_len(patch.final_len)?;
    }
    let sync_started = Instant::now();
    file.sync_all()?;
    after_writes_before_verify()?;
    Ok(sync_started.elapsed().as_millis())
}

fn rollback_and_fail(
    mut file: File,
    journal_path: &Path,
    target: &Path,
    parsed: &ParsedJournal,
    original_error: MediaError,
) -> Result<()> {
    let rollback = file.file_len().and_then(|current_len| {
        let ops = plan_rollback(
            current_len,
            parsed,
            TargetJournalMatch::MatchesInterruptedWrite,
        );
        execute_rollback_ops(&mut file, parsed, &ops)
    });
    match rollback {
        Ok(()) => {
            remove_journal_best_effort(journal_path);
            drop(file);
            Err(original_error)
        }
        Err(rollback_error) => {
            drop(file);
            Err(MediaError::General(format!(
                "{original_error}; rollback on '{}' also failed (journal kept at {}): {rollback_error}",
                crate::errors::sanitize_path_for_display(target),
                crate::errors::sanitize_path_for_display(journal_path)
            )))
        }
    }
}

fn restore_locked(
    file: &mut File,
    journal_path: &Path,
    parsed: &ParsedJournal,
) -> Result<RecoveryOutcome> {
    let classification = classify_target(file, parsed)?;
    if classification == TargetJournalMatch::Mismatch {
        set_journal_aside(journal_path)?;
        return Ok(RecoveryOutcome::SetAside);
    }
    let current_len = file.file_len()?;
    let ops = plan_rollback(current_len, parsed, classification);
    execute_rollback_ops(file, parsed, &ops)?;
    match std::fs::remove_file(journal_path) {
        Ok(()) => sync_parent_dir_best_effort(journal_path),
        Err(error) if error.kind() == io::ErrorKind::NotFound => {}
        Err(error) => return Err(MediaError::Io(error)),
    }
    Ok(RecoveryOutcome::RolledBack)
}

#[expect(
    clippy::disallowed_methods,
    reason = "moves a journal to a new unique name, so it cannot replace a user file"
)]
fn set_journal_aside(journal_path: &Path) -> Result<()> {
    let aside = journal_path.with_extension(format!("{}.unmatched", uuid::Uuid::new_v4().simple()));
    match std::fs::rename(journal_path, aside) {
        Ok(()) => sync_parent_dir_best_effort(journal_path),
        Err(error) if error.kind() == io::ErrorKind::NotFound => {}
        Err(error) => return Err(MediaError::Io(error)),
    }
    Ok(())
}

fn sync_parent_dir_strict(path: &Path) -> Result<()> {
    #[cfg(unix)]
    if let Some(parent) = path.parent() {
        let dir_path = if parent.as_os_str().is_empty() {
            Path::new(".")
        } else {
            parent
        };
        return sync_dir_strict_from_open(File::open(dir_path));
    }
    #[cfg(not(unix))]
    let _ = path;
    Ok(())
}

#[cfg(unix)]
fn sync_dir_strict_from_open(opened: io::Result<File>) -> Result<()> {
    let dir = match opened {
        Ok(dir) => dir,
        Err(error) if is_ignorable_dir_sync_error(&error) => return Ok(()),
        Err(error) => return Err(MediaError::Io(error)),
    };
    if let Err(error) = dir.sync_all() {
        if !is_ignorable_dir_sync_error(&error) {
            return Err(MediaError::Io(error));
        }
    }
    Ok(())
}

#[cfg(unix)]
fn is_ignorable_dir_sync_error(error: &io::Error) -> bool {
    matches!(
        error.kind(),
        io::ErrorKind::InvalidInput | io::ErrorKind::Unsupported | io::ErrorKind::PermissionDenied
    ) || matches!(
        error.raw_os_error(),
        Some(errno)
            if errno == rustix::io::Errno::INVAL.raw_os_error()
                || errno == rustix::io::Errno::BADF.raw_os_error()
                || errno == rustix::io::Errno::NOTSUP.raw_os_error()
                || errno == rustix::io::Errno::OPNOTSUPP.raw_os_error()
                || errno == rustix::io::Errno::ROFS.raw_os_error()
    )
}

fn sync_parent_dir_best_effort(path: &Path) {
    if let Err(error) = sync_parent_dir_strict(path) {
        log::warn!(
            "Parent folder fsync failed near {}: {error}",
            artifact_id(path)
        );
    }
}

fn remove_journal_best_effort(journal_path: &Path) {
    if let Err(error) = std::fs::remove_file(journal_path) {
        if error.kind() != io::ErrorKind::NotFound {
            log::warn!(
                "Failed to remove journal {}: {error}",
                artifact_id(journal_path)
            );
        }
    }
}

#[cfg(test)]
fn capture_journal(
    file: &mut File,
    original_file_len: u64,
    patch: &SurgicalPatch,
) -> Result<(Vec<JournalAnchor>, Vec<JournalExtent>, Vec<u8>)> {
    let (parsed, bytes) = capture_from_store(file, original_file_len, patch)?;
    Ok((parsed.anchors, parsed.extents, bytes))
}

#[cfg(test)]
pub(crate) fn plant_interrupted_patch_for_test(target: &Path, patch: &SurgicalPatch) {
    let original_len = std::fs::metadata(target).expect("stat target").len();
    let mut file = OpenOptions::new()
        .read(true)
        .write(true)
        .open(target)
        .expect("open target");
    let (_, journal_bytes) = capture_from_store(&mut file, original_len, patch).expect("capture");
    for edit in &patch.edits {
        file.write_all_at(edit.offset, &edit.data).expect("write");
    }
    file.set_len(patch.final_len).expect("set_len");
    drop(file);
    let journal_path = journal_path_for(target).expect("journal path");
    std::fs::write(&journal_path, &journal_bytes).expect("plant journal");
}
