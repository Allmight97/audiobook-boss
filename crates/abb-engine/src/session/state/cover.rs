use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use super::super::cover_address;
use super::super::title::Title;
use super::super::working_set::TitlesSnapshot;
use super::{CoverNotice, SessionState};
use crate::session::tag_cache::ReadTicket;
use crate::{AppError, AppErrorEnvelope};
use abb_media_pipeline::audio::AudioFile;
use abb_media_pipeline::metadata::{MetadataIntentPatch, PatchOp};

#[derive(Debug, Default)]
pub(super) struct Cover {
    pub(super) custom: bool,
    pub(super) loading: bool,
    pub(super) notice: Option<CoverNotice>,
    pub(super) notice_serial: u64,
    pub(super) displayed: Option<Arc<[u8]>>,
    pub(super) image_revision: u64,
    pub(super) request: u64,
}

#[derive(Debug, Default)]
pub(super) struct SourceCovers {
    written: u64,
    published: u64,
    revisions: HashMap<PathBuf, u64>,
}

impl SourceCovers {
    pub(super) fn record_write(&mut self, path: &Path) {
        self.written += 1;
        self.revisions.insert(path.to_path_buf(), self.written);
    }

    pub(super) fn unpublished(&self) -> bool {
        self.written != self.published
    }

    pub(super) fn publish(&mut self, titles: &mut TitlesSnapshot) {
        self.published = self.written;
        let files = titles.titles.iter_mut().flat_map(|title| {
            std::iter::once(&mut title.anchor)
                .chain(title.sources.iter_mut().map(|source| &mut source.file))
        });
        for file in files {
            let revision = self.revisions.get(&file.path).copied().unwrap_or(0);
            let address = cover_address::audio(&file.path, revision);
            if let Some(probed) = file.probed_mut() {
                probed.cover = Some(address);
            }
        }
    }
}

impl SessionState {
    pub(super) fn cover_owner(&self) -> Option<PathBuf> {
        let mut valid = self
            .working_set
            .selected_files()
            .into_iter()
            .filter(|file| file.is_ready());
        match (valid.next(), valid.next()) {
            (Some(file), None) => Some(file.path.clone()),
            _ => None,
        }
    }

    pub(super) fn cover_display_path(&self) -> Option<PathBuf> {
        let valid: Vec<&AudioFile> = self
            .working_set
            .selected_files()
            .into_iter()
            .filter(|file| file.is_ready())
            .collect();
        match valid.as_slice() {
            [] => self
                .working_set
                .titles()
                .iter()
                .map(Title::anchor)
                .find(|file| file.is_ready())
                .map(|file| file.path.clone()),
            [only] => Some(only.path.clone()),
            [first, rest @ ..] => {
                let cover = self.tags.effective_cover_ref(&first.path);
                rest.iter()
                    .all(|file| self.tags.effective_cover_ref(&file.path) == cover)
                    .then(|| first.path.clone())
            }
        }
    }

    pub(super) fn refresh_displayed_cover(&mut self) {
        let path = self.cover_display_path();
        let cover = path
            .as_deref()
            .and_then(|path| self.tags.effective_cover_ref(path));
        if cover != self.cover.displayed.as_deref() {
            self.cover.displayed = cover.map(Arc::<[u8]>::from);
            self.cover.image_revision += 1;
        }
    }

    pub(super) fn cover_read(&mut self) -> Option<ReadTicket> {
        let target = self.cover_read_target()?;
        let answered = self.tags.effective_cover_ref(&target).is_some()
            || self
                .tags
                .pending(&target)
                .is_some_and(|pending| pending.patch.cover_art.is_some())
            || self.tags.has_source_read(&target)
            || self.tags.is_reading(&target);
        if answered {
            return None;
        }
        self.tags.begin_read(&target)
    }

    pub(super) fn cover_read_target(&self) -> Option<PathBuf> {
        let selected = self.working_set.selected_files();
        selected
            .into_iter()
            .chain(self.working_set.titles().iter().map(Title::anchor))
            .find(|file| file.is_ready())
            .map(|file| file.path.clone())
    }

    pub(super) fn displayed_cover_address(&self) -> Option<String> {
        self.cover
            .displayed
            .is_some()
            .then(|| cover_address::session(self.cover.image_revision))
    }

    pub(crate) fn displayed_cover_at(&self, revision: u64) -> Option<Vec<u8>> {
        (self.cover.image_revision == revision)
            .then(|| self.cover.displayed.as_deref().map(<[u8]>::to_vec))
            .flatten()
    }

    pub(crate) fn lookup_offers_cover(&self, url: &str) -> bool {
        self.lookup.offers_cover(url)
    }

    pub(crate) fn lists_source(&self, path: &std::path::Path) -> bool {
        self.working_set
            .titles()
            .iter()
            .flat_map(Title::source_paths)
            .any(|source| source == path)
    }

    pub(super) fn set_cover_notice(&mut self, notice: CoverNotice) {
        self.cover.notice = Some(notice);
        self.cover.notice_serial += 1;
    }

    pub(crate) fn begin_cover_request(&mut self, from_url: bool) -> u64 {
        self.cover.request += 1;
        if from_url {
            self.cover.loading = true;
            self.cover.notice = None;
        }
        self.cover.request
    }

    pub(crate) fn cover_request(&self) -> u64 {
        self.cover.request
    }

    pub(crate) fn cover_url_required(&mut self) {
        self.set_cover_notice(CoverNotice::UrlRequired);
    }

    pub(crate) fn cover_url_not_web_address(&mut self) {
        self.set_cover_notice(CoverNotice::NotAnImageUrl);
    }

    pub(crate) fn apply_cover(&mut self, bytes: Vec<u8>) -> bool {
        let Some(owner) = self.cover_owner() else {
            return false;
        };
        self.tags.stage(
            &owner,
            &MetadataIntentPatch {
                cover_art: Some(PatchOp::Set(bytes)),
                ..Default::default()
            },
        );
        self.cover.custom = true;
        true
    }

    pub(crate) fn clear_cover(&mut self) {
        if let Some(owner) = self.cover_owner() {
            self.tags.stage(
                &owner,
                &MetadataIntentPatch {
                    cover_art: Some(PatchOp::Clear),
                    ..Default::default()
                },
            );
        }
        self.cover.custom = false;
        self.cover.notice = None;
        self.cover.loading = false;
        self.cover.request += 1;
    }

    pub(crate) fn cover_load_finished(
        &mut self,
        from_url: bool,
        result: Result<Vec<u8>, AppError>,
    ) -> bool {
        self.cover.loading = false;
        match result {
            Ok(bytes) => {
                let applied = self.apply_cover(bytes);
                if !applied {
                    self.set_cover_notice(CoverNotice::NoTitleForCover);
                } else if from_url {
                    self.set_cover_notice(CoverNotice::LoadedFromUrl);
                }
                applied
            }
            Err(error) => {
                log::error!("Failed to load cover art: {error}");
                self.set_cover_notice(CoverNotice::LoadFailed {
                    error: AppErrorEnvelope::from(&error),
                });
                false
            }
        }
    }
}
