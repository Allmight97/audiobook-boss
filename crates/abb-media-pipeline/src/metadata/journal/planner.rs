use super::codec::{anchor_windows, encode_journal, JournalAnchor, JournalExtent, ParsedJournal};
use crate::errors::{MediaError, Result};
use crate::metadata::mp4::writer::SurgicalPatch;
use sha2::{Digest, Sha256};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub(super) enum TargetJournalMatch {
    AlreadyOriginal,
    MatchesInterruptedWrite,
    Mismatch,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum RollbackOp {
    WriteExtent(usize),
    SetLen(u64),
    Sync,
}

pub(super) trait JournalStore {
    fn file_len(&mut self) -> Result<u64>;
    fn read_exact_at(&mut self, offset: u64, len: usize) -> Result<Vec<u8>>;
    fn write_all_at(&mut self, offset: u64, bytes: &[u8]) -> Result<()>;
    fn set_len(&mut self, len: u64) -> Result<()>;
    fn sync_all(&mut self) -> Result<()>;
}

pub(super) fn capture_from_store(
    store: &mut impl JournalStore,
    original_file_len: u64,
    patch: &SurgicalPatch,
) -> Result<(ParsedJournal, Vec<u8>)> {
    let windows = anchor_windows(original_file_len, patch);
    let mut anchors = Vec::with_capacity(windows.len());
    for (offset, len) in windows {
        let bytes = store.read_exact_at(offset, len as usize)?;
        let sha256: [u8; 32] = Sha256::digest(&bytes).into();
        anchors.push(JournalAnchor {
            offset,
            len,
            sha256,
        });
    }

    let mut extents = Vec::with_capacity(patch.edits.len() + 1);
    for edit in &patch.edits {
        let pre_len = if edit.offset < original_file_len {
            usize::try_from((original_file_len - edit.offset).min(edit.data.len() as u64))
                .unwrap_or(0)
        } else {
            0
        };
        let pre_bytes = store.read_exact_at(edit.offset, pre_len)?;
        extents.push(JournalExtent {
            offset: edit.offset,
            pre_bytes,
            post_bytes: edit.data.clone(),
        });
    }
    if patch.final_len < original_file_len {
        let tail_len = usize::try_from(original_file_len - patch.final_len).map_err(|_| {
            MediaError::General("Shrinking truncation tail exceeds memory".to_string())
        })?;
        let pre_bytes = store.read_exact_at(patch.final_len, tail_len)?;
        extents.push(JournalExtent {
            offset: patch.final_len,
            pre_bytes,
            post_bytes: Vec::new(),
        });
    }

    let bytes = encode_journal(original_file_len, patch.final_len, &anchors, &extents)?;
    let parsed = ParsedJournal {
        original_file_len,
        target_file_len: patch.final_len,
        anchors,
        extents,
    };
    Ok((parsed, bytes))
}

pub(super) fn classify_target(
    store: &mut impl JournalStore,
    parsed: &ParsedJournal,
) -> Result<TargetJournalMatch> {
    let current_len = store.file_len()?;
    let min_len = parsed.original_file_len.min(parsed.target_file_len);
    let max_len = parsed.original_file_len.max(parsed.target_file_len);
    if current_len < min_len || current_len > max_len {
        return Ok(TargetJournalMatch::Mismatch);
    }
    if !anchors_match(store, current_len, &parsed.anchors)? {
        return Ok(TargetJournalMatch::Mismatch);
    }
    let mut all_pre = current_len == parsed.original_file_len;
    for extent in &parsed.extents {
        match classify_extent(store, current_len, extent)? {
            Some(matches_all_pre) => all_pre &= matches_all_pre,
            None => return Ok(TargetJournalMatch::Mismatch),
        }
    }
    if all_pre {
        Ok(TargetJournalMatch::AlreadyOriginal)
    } else {
        Ok(TargetJournalMatch::MatchesInterruptedWrite)
    }
}

fn anchors_match(
    store: &mut impl JournalStore,
    current_len: u64,
    anchors: &[JournalAnchor],
) -> Result<bool> {
    for anchor in anchors {
        let Some(end) = anchor.offset.checked_add(u64::from(anchor.len)) else {
            return Ok(false);
        };
        if end > current_len {
            return Ok(false);
        }
        let actual = store.read_exact_at(anchor.offset, anchor.len as usize)?;
        let digest: [u8; 32] = Sha256::digest(&actual).into();
        if digest != anchor.sha256 {
            return Ok(false);
        }
    }
    Ok(true)
}

fn classify_extent(
    store: &mut impl JournalStore,
    current_len: u64,
    extent: &JournalExtent,
) -> Result<Option<bool>> {
    let max_span = extent.pre_bytes.len().max(extent.post_bytes.len()) as u64;
    let present_len =
        usize::try_from(current_len.saturating_sub(extent.offset).min(max_span)).unwrap_or(0);
    let actual = store.read_exact_at(extent.offset, present_len)?;
    let mut seen_zero_tail = false;
    for (idx, &byte) in actual.iter().enumerate() {
        let matches = match (extent.pre_bytes.get(idx), extent.post_bytes.get(idx)) {
            (Some(&pre), Some(&post)) => byte == pre || byte == post,
            (Some(&pre), None) => {
                if seen_zero_tail {
                    byte == 0
                } else if byte == pre {
                    true
                } else if byte == 0 {
                    seen_zero_tail = true;
                    true
                } else {
                    false
                }
            }
            (None, Some(&post)) => byte == post || byte == 0,
            (None, None) => false,
        };
        if !matches {
            return Ok(None);
        }
    }
    Ok(Some(
        present_len == extent.pre_bytes.len() && actual == extent.pre_bytes,
    ))
}

pub(super) fn plan_rollback(
    current_len: u64,
    parsed: &ParsedJournal,
    classification: TargetJournalMatch,
) -> Vec<RollbackOp> {
    match classification {
        TargetJournalMatch::Mismatch => Vec::new(),
        TargetJournalMatch::AlreadyOriginal => vec![RollbackOp::Sync],
        TargetJournalMatch::MatchesInterruptedWrite => {
            let mut ops = Vec::with_capacity(parsed.extents.len() + 2);
            for (idx, extent) in parsed.extents.iter().enumerate().rev() {
                if !extent.pre_bytes.is_empty() {
                    ops.push(RollbackOp::WriteExtent(idx));
                }
            }
            if current_len > parsed.original_file_len {
                ops.push(RollbackOp::SetLen(parsed.original_file_len));
            }
            ops.push(RollbackOp::Sync);
            ops
        }
    }
}

pub(super) fn execute_rollback_ops(
    store: &mut impl JournalStore,
    parsed: &ParsedJournal,
    ops: &[RollbackOp],
) -> Result<()> {
    for op in ops {
        match *op {
            RollbackOp::WriteExtent(idx) => {
                let extent = &parsed.extents[idx];
                store.write_all_at(extent.offset, &extent.pre_bytes)?;
            }
            RollbackOp::SetLen(len) => store.set_len(len)?,
            RollbackOp::Sync => store.sync_all()?,
        }
    }
    Ok(())
}
