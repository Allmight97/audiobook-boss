use crate::errors::{MediaError, Result};
use crate::metadata::mp4::writer::SurgicalPatch;
use sha2::{Digest, Sha256};

pub(super) const JOURNAL_MAGIC: &[u8; 8] = b"ABBJRN01";
pub(super) const ANCHOR_WINDOW_BYTES: u64 = 4096;

#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct JournalAnchor {
    pub(super) offset: u64,
    pub(super) len: u32,
    pub(super) sha256: [u8; 32],
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct JournalExtent {
    pub(super) offset: u64,
    pub(super) pre_bytes: Vec<u8>,
    pub(super) post_bytes: Vec<u8>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct ParsedJournal {
    pub(super) original_file_len: u64,
    pub(super) target_file_len: u64,
    pub(super) anchors: Vec<JournalAnchor>,
    pub(super) extents: Vec<JournalExtent>,
}

pub(super) fn untouched_intervals(
    original_file_len: u64,
    patch: &SurgicalPatch,
) -> Vec<(u64, u64)> {
    let mut covered = Vec::with_capacity(patch.edits.len() + 1);
    for edit in &patch.edits {
        let start = edit.offset.min(original_file_len);
        let end = edit
            .offset
            .saturating_add(edit.data.len() as u64)
            .min(original_file_len);
        if start < end {
            covered.push((start, end));
        }
    }
    if patch.final_len < original_file_len {
        covered.push((patch.final_len, original_file_len));
    }
    covered.sort_unstable();
    let mut untouched = Vec::new();
    let mut cursor = 0u64;
    for (start, end) in covered {
        if cursor < start {
            untouched.push((cursor, start));
        }
        cursor = cursor.max(end);
    }
    if cursor < original_file_len {
        untouched.push((cursor, original_file_len));
    }
    untouched
}

pub(super) fn anchor_windows(original_file_len: u64, patch: &SurgicalPatch) -> Vec<(u64, u32)> {
    let intervals = untouched_intervals(original_file_len, patch);
    if intervals.is_empty() {
        return Vec::new();
    }
    let first = intervals[0];
    let largest = intervals
        .iter()
        .copied()
        .max_by_key(|(start, end)| end - start)
        .unwrap_or(first);
    let last = intervals[intervals.len() - 1];

    let mut windows: Vec<(u64, u32)> = Vec::with_capacity(3);
    push_anchor_window(
        &mut windows,
        first.0,
        (first.1 - first.0).min(ANCHOR_WINDOW_BYTES),
    );
    let largest_len = (largest.1 - largest.0).min(ANCHOR_WINDOW_BYTES);
    let largest_off = largest.0 + ((largest.1 - largest.0) - largest_len) / 2;
    push_anchor_window(&mut windows, largest_off, largest_len);
    let last_len = (last.1 - last.0).min(ANCHOR_WINDOW_BYTES);
    push_anchor_window(&mut windows, last.1 - last_len, last_len);
    windows
}

fn push_anchor_window(windows: &mut Vec<(u64, u32)>, offset: u64, len: u64) {
    let Ok(len) = u32::try_from(len) else {
        return;
    };
    if len == 0 || windows.contains(&(offset, len)) {
        return;
    }
    windows.push((offset, len));
}

pub(super) fn encode_journal(
    original_file_len: u64,
    target_file_len: u64,
    anchors: &[JournalAnchor],
    extents: &[JournalExtent],
) -> Result<Vec<u8>> {
    let anchor_count = u32::try_from(anchors.len())
        .map_err(|_| MediaError::General("Too many journal anchors".to_string()))?;
    let count = u32::try_from(extents.len())
        .map_err(|_| MediaError::General("Too many journal extents".to_string()))?;
    let mut out = Vec::new();
    out.extend_from_slice(JOURNAL_MAGIC);
    out.extend_from_slice(&original_file_len.to_be_bytes());
    out.extend_from_slice(&target_file_len.to_be_bytes());
    out.extend_from_slice(&anchor_count.to_be_bytes());
    for anchor in anchors {
        out.extend_from_slice(&anchor.offset.to_be_bytes());
        out.extend_from_slice(&anchor.len.to_be_bytes());
        out.extend_from_slice(&anchor.sha256);
    }
    out.extend_from_slice(&count.to_be_bytes());
    for extent in extents {
        let pre_len = u32::try_from(extent.pre_bytes.len())
            .map_err(|_| MediaError::General("Pre-image extent exceeds u32".to_string()))?;
        let post_len = u32::try_from(extent.post_bytes.len())
            .map_err(|_| MediaError::General("Post-image extent exceeds u32".to_string()))?;
        out.extend_from_slice(&extent.offset.to_be_bytes());
        out.extend_from_slice(&pre_len.to_be_bytes());
        out.extend_from_slice(&extent.pre_bytes);
        out.extend_from_slice(&post_len.to_be_bytes());
        out.extend_from_slice(&extent.post_bytes);
    }
    let checksum: [u8; 32] = Sha256::digest(&out).into();
    out.extend_from_slice(&checksum);
    Ok(out)
}

pub(super) fn parse_and_verify_journal(bytes: &[u8]) -> Option<ParsedJournal> {
    if bytes.len() < 8 + 8 + 8 + 4 + 4 + 32 || &bytes[0..8] != JOURNAL_MAGIC {
        return None;
    }
    let payload_len = bytes.len() - 32;
    let payload = &bytes[..payload_len];
    let actual_digest: [u8; 32] = Sha256::digest(payload).into();
    if actual_digest.as_slice() != &bytes[payload_len..] {
        return None;
    }
    let original_file_len = read_u64_be(payload, 8)?;
    let target_file_len = read_u64_be(payload, 16)?;
    let mut pos = 24usize;
    let anchors = parse_anchors(payload, &mut pos)?;
    let extents = parse_extents(payload, &mut pos)?;
    if pos != payload.len() {
        return None;
    }
    Some(ParsedJournal {
        original_file_len,
        target_file_len,
        anchors,
        extents,
    })
}

fn parse_anchors(payload: &[u8], pos: &mut usize) -> Option<Vec<JournalAnchor>> {
    let count = read_u32_be(payload, *pos)? as usize;
    *pos += 4;
    let mut anchors = Vec::with_capacity(count.min(1024));
    for _ in 0..count {
        let end = pos.checked_add(44)?;
        if end > payload.len() {
            return None;
        }
        let offset = read_u64_be(payload, *pos)?;
        let len = read_u32_be(payload, *pos + 8)?;
        let mut sha256 = [0u8; 32];
        sha256.copy_from_slice(&payload[*pos + 12..end]);
        *pos = end;
        anchors.push(JournalAnchor {
            offset,
            len,
            sha256,
        });
    }
    Some(anchors)
}

fn read_len_prefixed_bytes(payload: &[u8], pos: &mut usize) -> Option<Vec<u8>> {
    let len = read_u32_be(payload, *pos)? as usize;
    let start = pos.checked_add(4)?;
    let end = start.checked_add(len)?;
    if end > payload.len() {
        return None;
    }
    *pos = end;
    Some(payload[start..end].to_vec())
}

fn parse_extents(payload: &[u8], pos: &mut usize) -> Option<Vec<JournalExtent>> {
    let count = read_u32_be(payload, *pos)? as usize;
    *pos += 4;
    let mut extents = Vec::with_capacity(count.min(1024));
    for _ in 0..count {
        let offset = read_u64_be(payload, *pos)?;
        *pos += 8;
        let pre_bytes = read_len_prefixed_bytes(payload, pos)?;
        let post_bytes = read_len_prefixed_bytes(payload, pos)?;
        extents.push(JournalExtent {
            offset,
            pre_bytes,
            post_bytes,
        });
    }
    Some(extents)
}

fn read_u64_be(bytes: &[u8], at: usize) -> Option<u64> {
    let slice: [u8; 8] = bytes.get(at..at + 8)?.try_into().ok()?;
    Some(u64::from_be_bytes(slice))
}

fn read_u32_be(bytes: &[u8], at: usize) -> Option<u32> {
    let slice: [u8; 4] = bytes.get(at..at + 4)?.try_into().ok()?;
    Some(u32::from_be_bytes(slice))
}
