use abb_media_pipeline::audio::{AudioFile, TitleStatus};

pub(super) fn displayed<'a>(
    anchor: &AudioFile,
    sources: impl Iterator<Item = &'a AudioFile> + Clone,
) -> AudioFile {
    let mut shown = anchor.clone();
    shown.status = combined(sources, &mut shown.error);
    shown
}

fn combined<'a>(
    mut sources: impl Iterator<Item = &'a AudioFile> + Clone,
    error: &mut Option<String>,
) -> TitleStatus {
    let failed = sources
        .clone()
        .find(|source| source.status == TitleStatus::Failed);
    let removed = sources.find(|source| source.status == TitleStatus::RemovedFinished);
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
