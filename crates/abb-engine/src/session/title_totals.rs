use serde::Serialize;

use abb_media_pipeline::audio::{AudioFile, ProbedAudio};
use abb_media_pipeline::metadata::{join_chapters, JoinedSource};
use abb_media_pipeline::processing::preview_config::title_seconds;
use abb_media_pipeline::processing::PREVIEW_SECONDS;

#[derive(Debug, Clone, PartialEq, Serialize, specta::Type)]
#[serde(rename_all = "camelCase")]
pub struct TitleTotals {
    #[specta(type = specta_typescript::Number)]
    pub chapter_count: usize,
    pub duration_seconds: f64,
    pub size_bytes: f64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, specta::Type)]
#[serde(rename_all = "camelCase")]
pub struct PreviewLength {
    pub shortest_seconds: u32,
    pub longest_seconds: u32,
}

impl PreviewLength {
    fn spanning(title_seconds: &[u32]) -> Self {
        let standard = PREVIEW_SECONDS as u32;
        Self {
            shortest_seconds: title_seconds.iter().copied().min().unwrap_or(standard),
            longest_seconds: title_seconds.iter().copied().max().unwrap_or(standard),
        }
    }
}

#[derive(Debug, Clone)]
pub(super) struct ListTotals {
    pub by_title: Vec<TitleTotals>,
    pub total_size_bytes: f64,
    pub preview_length: PreviewLength,
}

pub(super) fn list_totals<'a>(titles: impl IntoIterator<Item = Vec<&'a AudioFile>>) -> ListTotals {
    let mut by_title = Vec::new();
    let mut total_size_bytes = 0.0;
    let mut preview_seconds = Vec::new();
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
        let durations: Vec<f64> = valid.iter().map(|(_, probed)| probed.duration).collect();
        if !durations.is_empty() {
            preview_seconds.push(title_seconds(&durations).round() as u32);
        }
        by_title.push(TitleTotals {
            chapter_count: join_chapters(&joined_sources).count,
            duration_seconds: durations
                .iter()
                .fold(0.0, |total, duration| total + duration),
            size_bytes,
        });
    }
    ListTotals {
        by_title,
        total_size_bytes,
        preview_length: PreviewLength::spanning(&preview_seconds),
    }
}

#[cfg(test)]
#[path = "title_totals_tests.rs"]
mod tests;
