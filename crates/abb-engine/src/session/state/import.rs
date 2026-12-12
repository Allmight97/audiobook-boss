use std::collections::HashMap;
use std::path::PathBuf;

use super::SessionState;
use crate::session::working_set::InputNotice;
use abb_media_pipeline::audio::{AudioFile, SkippedImportPath};
use abb_media_pipeline::output_artifact::SupplementalProcessingAsset;

impl SessionState {
    pub(crate) fn import_local(
        &mut self,
        files: Vec<AudioFile>,
        companions: &HashMap<PathBuf, Vec<SupplementalProcessingAsset>>,
        skipped: &[SkippedImportPath],
    ) {
        let default_audio = self.audio.request();
        self.working_set.append_analyzed(files, &default_audio);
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
        if !skipped.is_empty() {
            self.working_set.set_notice(InputNotice::SkippedPaths {
                skipped: skipped.to_vec(),
            });
        }
    }
}
