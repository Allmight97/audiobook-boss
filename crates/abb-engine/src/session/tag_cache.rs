use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};

use abb_media_pipeline::metadata::{AudiobookMetadata, MetadataIntentPatch, PatchOp};

#[derive(Debug)]
pub(crate) struct ReadTicket {
    pub(crate) path: PathBuf,
    token: u64,
}

#[derive(Debug, Clone)]
pub(crate) struct PendingIntent {
    pub(crate) patch: MetadataIntentPatch,
    pub(crate) revision: u64,
}

#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
enum SourceReadState {
    #[default]
    Unread,
    Reading(u64),
    Read,
}

#[derive(Debug, Default)]
struct PathTagEntry {
    imported: Option<AudiobookMetadata>,
    known: Option<AudiobookMetadata>,
    pending: Option<PendingIntent>,
    read_state: SourceReadState,
}

impl PathTagEntry {
    fn base(&self) -> Option<&AudiobookMetadata> {
        self.imported.as_ref().or(self.known.as_ref())
    }
}

#[derive(Debug, Default)]
pub(crate) struct TagCache {
    entries: HashMap<PathBuf, PathTagEntry>,
    next_token: u64,
    next_revision: u64,
}

impl TagCache {
    pub(crate) fn note_imported(&mut self, path: &Path, text: AudiobookMetadata) {
        let entry = self.entries.entry(path.to_path_buf()).or_default();
        if entry.read_state != SourceReadState::Read && entry.known.is_none() {
            entry.imported = Some(text);
        }
    }

    pub(crate) fn begin_read(&mut self, path: &Path) -> Option<ReadTicket> {
        let entry = self.entries.entry(path.to_path_buf()).or_default();
        let token = match entry.read_state {
            SourceReadState::Read => return None,
            SourceReadState::Reading(token) => token,
            SourceReadState::Unread => {
                self.next_token += 1;
                entry.read_state = SourceReadState::Reading(self.next_token);
                self.next_token
            }
        };
        Some(ReadTicket {
            path: path.to_path_buf(),
            token,
        })
    }

    pub(crate) fn awaits(&self, ticket: &ReadTicket) -> bool {
        self.entries
            .get(&ticket.path)
            .is_some_and(|entry| entry.read_state == SourceReadState::Reading(ticket.token))
    }

    pub(crate) fn complete_read(
        &mut self,
        ticket: &ReadTicket,
        metadata: AudiobookMetadata,
    ) -> bool {
        let Some(entry) = self.entries.get_mut(&ticket.path) else {
            return false;
        };
        if entry.read_state != SourceReadState::Reading(ticket.token) {
            return false;
        }
        entry.read_state = SourceReadState::Read;
        entry.imported = None;
        entry.known.get_or_insert_default().fill_from(metadata);
        true
    }

    pub(crate) fn read_failed(&mut self, ticket: &ReadTicket) {
        if let Some(entry) = self.entries.get_mut(&ticket.path) {
            if entry.read_state == SourceReadState::Reading(ticket.token) {
                entry.read_state = SourceReadState::Unread;
            }
        }
    }

    pub(crate) fn is_reading(&self, path: &Path) -> bool {
        self.entries
            .get(path)
            .is_some_and(|entry| matches!(entry.read_state, SourceReadState::Reading(_)))
    }

    pub(crate) fn has_source_read(&self, path: &Path) -> bool {
        self.entries
            .get(path)
            .is_some_and(|entry| entry.read_state == SourceReadState::Read)
    }

    pub(crate) fn effective(&self, path: &Path) -> Option<AudiobookMetadata> {
        let entry = self.entries.get(path)?;
        match &entry.pending {
            Some(pending) => Some(
                pending
                    .patch
                    .overlay(entry.base().unwrap_or(&AudiobookMetadata::default())),
            ),
            None => entry.base().cloned(),
        }
    }

    pub(crate) fn effective_cover_ref(&self, path: &Path) -> Option<&[u8]> {
        let entry = self.entries.get(path)?;
        let cover = match entry
            .pending
            .as_ref()
            .and_then(|p| p.patch.cover_art.as_ref())
        {
            Some(PatchOp::Set(bytes)) => Some(bytes.as_slice()),
            Some(PatchOp::Clear) => None,
            None => entry
                .base()
                .and_then(|metadata| metadata.cover_art.as_deref()),
        };
        cover.filter(|bytes| !bytes.is_empty())
    }

    pub(crate) fn effective_album_sort(&self, path: &Path) -> Option<&str> {
        let entry = self.entries.get(path)?;
        match entry
            .pending
            .as_ref()
            .and_then(|p| p.patch.album_sort.as_ref())
        {
            Some(PatchOp::Set(value)) => Some(value.as_str()),
            Some(PatchOp::Clear) => None,
            None => entry
                .base()
                .and_then(|metadata| metadata.album_sort.as_deref()),
        }
    }

    pub(crate) fn is_changed_by(&self, path: &Path, patch: &MetadataIntentPatch) -> bool {
        if !patch.is_actionable() {
            return false;
        }
        if !self.has_source_read(path) {
            return true;
        }
        let current = self.effective(path).unwrap_or_default();
        patch.overlay(&current) != current
    }

    pub(crate) fn stage(&mut self, path: &Path, patch: &MetadataIntentPatch) {
        if !self.is_changed_by(path, patch) {
            return;
        }
        self.next_revision += 1;
        let entry = self.entries.entry(path.to_path_buf()).or_default();
        let pending = entry.pending.get_or_insert_with(|| PendingIntent {
            patch: MetadataIntentPatch::default(),
            revision: 0,
        });
        pending.patch.merge(patch);
        pending.revision = self.next_revision;
    }

    pub(crate) fn pending(&self, path: &Path) -> Option<&PendingIntent> {
        self.entries
            .get(path)
            .and_then(|entry| entry.pending.as_ref())
    }

    pub(crate) fn has_pending(&self) -> bool {
        self.entries.values().any(|entry| entry.pending.is_some())
    }

    pub(crate) fn commit_saved(&mut self, path: &Path, saved: &MetadataIntentPatch, revision: u64) {
        let entry = self.entries.entry(path.to_path_buf()).or_default();
        if matches!(entry.read_state, SourceReadState::Reading(_)) {
            entry.read_state = SourceReadState::Unread;
        }
        let known = entry.known.get_or_insert_default();
        *known = saved.overlay(known);
        if let Some(imported) = &mut entry.imported {
            *imported = saved.overlay(imported);
        }
        if entry
            .pending
            .as_ref()
            .is_some_and(|pending| pending.revision == revision)
        {
            entry.pending = None;
        }
    }

    pub(crate) fn retain_paths(&mut self, live: &HashSet<PathBuf>) {
        self.entries.retain(|path, _| live.contains(path));
    }

    pub(crate) fn clear(&mut self) {
        self.entries.clear();
    }
}

#[cfg(test)]
#[path = "tag_cache_tests.rs"]
mod tests;
