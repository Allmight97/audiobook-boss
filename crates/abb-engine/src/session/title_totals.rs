use std::collections::BTreeMap;

use serde::Serialize;

use abb_media_pipeline::audio::AudioFile;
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
    pub by_title: BTreeMap<String, TitleTotals>,
    pub total_size_bytes: f64,
    pub preview_length: PreviewLength,
}

fn accepted_chapter_count(file: &AudioFile) -> usize {
    file.chapter_plan
        .as_ref()
        .map_or(file.chapters.len(), |plan| plan.chapters.len())
}

pub(super) fn title_totals(
    files: &[AudioFile],
    title_sources: &BTreeMap<String, Vec<AudioFile>>,
) -> ListTotals {
    let mut by_title = BTreeMap::new();
    let mut total_size_bytes = 0.0;
    let mut preview_seconds = Vec::new();
    for file in files {
        let sources = title_sources
            .get(&file.input_id)
            .map_or(std::slice::from_ref(file), Vec::as_slice);
        let valid: Vec<&AudioFile> = sources.iter().filter(|source| source.is_ready()).collect();
        let size_of = |source: &AudioFile| source.size.unwrap_or(0.0);
        let joined_sources: Vec<_> = valid
            .iter()
            .map(|source| JoinedSource {
                path: &source.path,
                duration: source.duration,
                chapters: accepted_chapter_count(source),
            })
            .collect();
        total_size_bytes += valid.iter().map(|source| size_of(source)).sum::<f64>();
        if !valid.is_empty() {
            let durations: Vec<f64> = valid
                .iter()
                .map(|source| source.duration.unwrap_or_default())
                .collect();
            preview_seconds.push(title_seconds(&durations).round() as u32);
        }
        by_title.insert(
            file.input_id.clone(),
            TitleTotals {
                chapter_count: join_chapters(&joined_sources).count,
                duration_seconds: sources
                    .iter()
                    .map(|source| source.duration.unwrap_or(0.0))
                    .sum(),
                size_bytes: sources.iter().map(size_of).sum(),
            },
        );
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
