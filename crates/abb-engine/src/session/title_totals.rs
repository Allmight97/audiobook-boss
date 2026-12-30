use abb_media_pipeline::audio::{AudioFile, ProbedAudio};
use abb_media_pipeline::metadata::{join_chapters, JoinedSource};

#[derive(Debug, Clone, PartialEq)]
pub struct TitleTotals {
    pub chapter_count: usize,
    pub duration_seconds: f64,
    pub size_bytes: f64,
}

#[derive(Debug, Clone)]
pub(super) struct ListTotals {
    pub by_title: Vec<TitleTotals>,
    pub total_size_bytes: f64,
}

pub(super) fn list_totals<'a>(titles: impl IntoIterator<Item = Vec<&'a AudioFile>>) -> ListTotals {
    let mut by_title = Vec::new();
    let mut total_size_bytes = 0.0;
    for sources in titles {
        let valid: Vec<(&AudioFile, &ProbedAudio)> = sources
            .iter()
            .filter_map(|source| source.probed().map(|probed| (*source, probed)))
            .collect();
        let joined_sources: Vec<_> = valid
            .iter()
            .map(|(source, probed)| JoinedSource {
                path: &source.path,
                duration: Some(probed.duration),
                chapters: probed.chapter_plan.chapters.len(),
            })
            .collect();
        let size_bytes = valid
            .iter()
            .fold(0.0, |total, (_, probed)| total + probed.size);
        total_size_bytes += size_bytes;
        by_title.push(TitleTotals {
            chapter_count: join_chapters(&joined_sources).count,
            duration_seconds: valid
                .iter()
                .fold(0.0, |total, (_, probed)| total + probed.duration),
            size_bytes,
        });
    }
    ListTotals {
        by_title,
        total_size_bytes,
    }
}

#[cfg(test)]
#[path = "title_totals_tests.rs"]
mod tests;
