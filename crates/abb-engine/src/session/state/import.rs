use std::collections::HashMap;
use std::path::PathBuf;

use super::SessionState;
use crate::session::working_set::InputNotice;
use abb_media_pipeline::audio::{AudioFile, SkippedImportPath};
use abb_media_pipeline::metadata::AudiobookMetadata;
use abb_media_pipeline::output_artifact::SupplementalProcessingAsset;

pub(crate) struct ImportRun {
    companions: HashMap<PathBuf, Vec<SupplementalProcessingAsset>>,
    skipped: Vec<SkippedImportPath>,
    expected: usize,
    landed: usize,
    added: usize,
    accepted_after: u64,
    started_empty: Option<bool>,
}

impl ImportRun {
    pub(crate) fn new(
        accepted_after: u64,
        expected: usize,
        companions: HashMap<PathBuf, Vec<SupplementalProcessingAsset>>,
        skipped: Vec<SkippedImportPath>,
    ) -> Self {
        Self {
            companions,
            skipped,
            expected,
            landed: 0,
            added: 0,
            accepted_after,
            started_empty: None,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Landing {
    More,
    Finished,
}

impl SessionState {
    pub(crate) fn land_import(&mut self, run: &mut ImportRun, files: Vec<AudioFile>) -> Landing {
        if self.working_set.clears() != run.accepted_after {
            return Landing::Finished;
        }
        let started_empty = *run
            .started_empty
            .get_or_insert(self.working_set.titles().is_empty());
        run.landed += files.len();
        let default_audio = self.audio.request();
        run.added += self.working_set.append(files, &default_audio);
        self.attach_offered_companions(&run.companions);
        if run.landed < run.expected {
            return Landing::More;
        }
        self.working_set.finish_append(started_empty, run.added);
        if !run.skipped.is_empty() {
            self.working_set.set_notice(InputNotice::SkippedPaths {
                skipped: std::mem::take(&mut run.skipped),
            });
        }
        Landing::Finished
    }

    fn attach_offered_companions(
        &mut self,
        companions: &HashMap<PathBuf, Vec<SupplementalProcessingAsset>>,
    ) {
        let offered: Vec<(String, Vec<SupplementalProcessingAsset>)> = self
            .working_set
            .titles()
            .iter()
            .flat_map(|title| title.sources())
            .filter(|source| source.file.is_ready() && source.companions.is_empty())
            .filter_map(|source| {
                let assets = companions.get(&source.file.path)?;
                Some((source.file.input_id.clone(), assets.clone()))
            })
            .collect();
        for (input_id, assets) in offered {
            self.working_set.attach_companions(&input_id, assets);
        }
    }

    pub(crate) fn note_imported_tags(&mut self, read: Vec<(PathBuf, AudiobookMetadata)>) {
        for (path, text) in read {
            self.tags.note_imported(&path, text);
        }
    }
}
