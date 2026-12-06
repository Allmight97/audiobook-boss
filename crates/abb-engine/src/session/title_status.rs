use std::collections::BTreeMap;

use abb_media_pipeline::audio::{AudioFile, TitleStatus};

pub(super) fn publish(files: &mut [AudioFile], title_sources: &BTreeMap<String, Vec<AudioFile>>) {
    for file in files {
        if let Some(sources) = title_sources.get(&file.input_id) {
            file.status = combined(sources, &mut file.error);
        }
    }
}

fn combined(sources: &[AudioFile], error: &mut Option<String>) -> TitleStatus {
    let failed = sources
        .iter()
        .find(|source| source.status == TitleStatus::Failed);
    let removed = sources
        .iter()
        .find(|source| source.status == TitleStatus::RemovedFinished);
    let Some(unusable) = failed.or(removed) else {
        return TitleStatus::Ready;
    };
    if unusable.error.is_some() {
        error.clone_from(&unusable.error);
    }
    unusable.status
}

#[cfg(test)]
#[path = "title_status_tests.rs"]
mod tests;
