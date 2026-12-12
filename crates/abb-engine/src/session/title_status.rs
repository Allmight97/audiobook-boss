use abb_media_pipeline::audio::{AudioFile, AudioStatus};

pub(super) fn displayed<'a>(
    anchor: &AudioFile,
    sources: impl Iterator<Item = &'a AudioFile> + Clone,
) -> AudioFile {
    let mut shown = anchor.clone();
    if let Some(status) = unusable(sources) {
        shown.status = status;
    }
    shown
}

fn unusable<'a>(mut sources: impl Iterator<Item = &'a AudioFile> + Clone) -> Option<AudioStatus> {
    let failed = sources
        .clone()
        .find(|source| matches!(source.status, AudioStatus::Failed { .. }));
    failed
        .or_else(|| sources.find(|source| matches!(source.status, AudioStatus::RemovedFinished)))
        .map(|source| source.status.clone())
}

#[cfg(test)]
#[path = "title_status_tests.rs"]
mod tests;
