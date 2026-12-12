use std::path::PathBuf;

use serde::Serialize;

use abb_media_pipeline::audio::{AudioFile, AudioStatus, TitleAudioRequest};
use abb_media_pipeline::output_artifact::SupplementalProcessingAsset;
use abb_media_pipeline::processing::{PayloadTitle, TitleSource};

use super::title_totals::TitleTotals;

#[derive(Debug, Clone, Serialize, specta::Type)]
#[serde(rename_all = "camelCase")]
pub struct TitleSnapshot {
    pub anchor: AudioFile,
    pub sources: Vec<SourceSnapshot>,
    pub totals: TitleTotals,
}

#[derive(Debug, Clone, Serialize, specta::Type)]
#[serde(rename_all = "camelCase")]
pub struct SourceSnapshot {
    pub file: AudioFile,
    pub companions: Vec<String>,
}

#[derive(Debug, Clone)]
pub(crate) struct Source {
    pub(crate) file: AudioFile,
    pub(crate) companions: Vec<SupplementalProcessingAsset>,
    request: TitleAudioRequest,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum ChoiceState {
    Chosen,
    Required,
}

#[derive(Debug, Clone)]
pub(crate) struct Title {
    sources: Vec<Source>,
    anchor: usize,
    choice: ChoiceState,
}

impl Title {
    pub(crate) fn new(file: AudioFile, request: TitleAudioRequest) -> Self {
        Self {
            sources: vec![Source {
                file,
                companions: Vec::new(),
                request,
            }],
            anchor: 0,
            choice: ChoiceState::Chosen,
        }
    }

    pub(crate) fn id(&self) -> &str {
        &self.anchor().input_id
    }

    pub(crate) fn anchor(&self) -> &AudioFile {
        &self.sources[self.anchor].file
    }

    pub(crate) fn sources(&self) -> &[Source] {
        &self.sources
    }

    pub(crate) fn files(&self) -> impl Iterator<Item = &AudioFile> + Clone {
        self.sources.iter().map(|source| &source.file)
    }

    pub(crate) fn source_files(&self) -> Vec<AudioFile> {
        self.files().cloned().collect()
    }

    pub(super) fn sources_mut(&mut self) -> impl Iterator<Item = &mut Source> {
        self.sources.iter_mut()
    }

    pub(crate) fn is_grouped(&self) -> bool {
        self.sources.len() > 1
    }

    pub(crate) fn request(&self) -> &TitleAudioRequest {
        &self.sources[self.anchor].request
    }

    pub(crate) fn choice_required(&self) -> bool {
        self.choice == ChoiceState::Required
    }

    pub(super) fn choose(&mut self, request: TitleAudioRequest) -> bool {
        self.sources[self.anchor].request = request;
        std::mem::replace(&mut self.choice, ChoiceState::Chosen) == ChoiceState::Required
    }

    pub(crate) fn is_finished(&self) -> bool {
        self.files()
            .any(|file| matches!(file.status, AudioStatus::RemovedFinished))
    }

    pub(crate) fn is_submittable(&self) -> bool {
        !self.is_finished() && self.anchor().is_ready()
    }

    pub(super) fn joined(titles: Vec<Self>) -> Option<Self> {
        let first = titles.first()?;
        let request = first.request().clone();
        let required = titles
            .iter()
            .any(|title| title.choice_required() || *title.request() != request);
        let anchor = first.anchor;
        Some(Self {
            sources: titles.into_iter().flat_map(|title| title.sources).collect(),
            anchor,
            choice: if required {
                ChoiceState::Required
            } else {
                ChoiceState::Chosen
            },
        })
    }

    pub(super) fn split(self) -> Vec<Self> {
        self.sources
            .into_iter()
            .map(|source| Self {
                sources: vec![source],
                anchor: 0,
                choice: ChoiceState::Chosen,
            })
            .collect()
    }

    pub(super) fn reorder(&mut self, from: usize, to: usize) -> bool {
        let count = self.sources.len();
        if from == to || from >= count || to >= count {
            return false;
        }
        let moved = self.sources.remove(from);
        self.sources.insert(to, moved);
        self.anchor = moved_index(self.anchor, from, to);
        true
    }

    pub(crate) fn payload(&self, audio_request: TitleAudioRequest) -> PayloadTitle {
        let path = |file: &AudioFile| file.path.to_string_lossy().into_owned();
        PayloadTitle {
            input_id: self.id().to_string(),
            anchor: path(self.anchor()),
            sources: self
                .sources
                .iter()
                .map(|source| TitleSource {
                    path: path(&source.file),
                    input_id: source.file.input_id.clone(),
                    chapter_plan: source
                        .file
                        .probed()
                        .map(|probed| probed.chapter_plan.clone()),
                    companions: source.companions.clone(),
                })
                .collect(),
            audio_request,
        }
    }

    pub(crate) fn source_paths(&self) -> impl Iterator<Item = &PathBuf> {
        self.files().map(|file| &file.path)
    }
}

pub(super) fn moved_index(index: usize, from: usize, to: usize) -> usize {
    if index == from {
        to
    } else if from < to && index > from && index <= to {
        index - 1
    } else if from > to && index >= to && index < from {
        index + 1
    } else {
        index
    }
}
