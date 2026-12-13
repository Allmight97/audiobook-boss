use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::metadata_save::Rewrite;
use crate::AppErrorEnvelope;
use abb_media_pipeline::audio::{AudioFile, AudioStatus, TitleAudioRequest};
use abb_media_pipeline::metadata::{CueChoice, CueStatus, MetadataIntentPatch, PatchOp};
use abb_media_pipeline::natural_order::natural_cmp;
use abb_media_pipeline::output_artifact::SupplementalProcessingAsset;

use super::title::{moved_index, Source, SourceSnapshot, Title, TitleSnapshot};
use super::title_status;
use super::title_totals::{list_totals, PreviewLength};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum SortDirection {
    #[default]
    None,
    Ascending,
    Descending,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SelectionModifiers {
    pub multi: bool,
    pub range: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum MoveDirection {
    Up,
    Down,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum InputNotice {
    OrderLocked,
    #[serde(rename_all = "camelCase")]
    NoSupportedFiles {
        formats_text: String,
    },
    DuplicatesOnly,
    SkippedPaths {
        skipped: Vec<abb_media_pipeline::audio::SkippedImportPath>,
    },
    AnalysisFailed {
        error: AppErrorEnvelope,
    },
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TitlesSnapshot {
    pub revision: u64,
    pub titles: Vec<TitleSnapshot>,
    pub total_size_bytes: f64,
    pub preview_length: PreviewLength,
    pub sort_direction: SortDirection,
    pub order_locked: bool,
    pub notice: Option<InputNotice>,
    pub order_differs_from_import: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SelectionSnapshot {
    pub revision: u64,
    pub selected_indices: Vec<usize>,
    pub selected_anchor: Option<usize>,
    pub selected_lead: Option<usize>,
    pub can_group: bool,
}

#[derive(Debug, Clone, Default)]
pub(crate) struct WorkingSet {
    titles: Vec<Title>,
    selected_indices: Vec<usize>,
    selected_anchor: Option<usize>,
    selected_lead: Option<usize>,
    sort_direction: SortDirection,
    order_locked: bool,
    notice: Option<InputNotice>,
    import_ordinal_by_path: HashMap<PathBuf, u64>,
    next_import_ordinal: u64,
    titles_changes: u64,
    audio_changes: u64,
}

impl WorkingSet {
    pub(crate) fn snapshot(&self, revision: u64) -> TitlesSnapshot {
        let totals = list_totals(self.titles.iter().map(|title| title.files().collect()));
        let titles = self
            .titles
            .iter()
            .zip(totals.by_title)
            .map(|(title, totals)| TitleSnapshot {
                anchor: title_status::displayed(title.anchor(), title.files()),
                sources: title
                    .sources()
                    .iter()
                    .map(|source| SourceSnapshot {
                        file: source.file.clone(),
                        companions: source
                            .companions
                            .iter()
                            .map(|asset| asset.file_name.clone())
                            .collect(),
                    })
                    .collect(),
                totals,
            })
            .collect();
        TitlesSnapshot {
            revision,
            titles,
            total_size_bytes: totals.total_size_bytes,
            preview_length: totals.preview_length,
            sort_direction: self.sort_direction,
            order_locked: self.order_locked,
            notice: self.notice.clone(),
            order_differs_from_import: self.order_differs_from_import(),
        }
    }

    pub(crate) fn selection(&self, revision: u64) -> SelectionSnapshot {
        SelectionSnapshot {
            revision,
            selected_indices: self.selected_indices.clone(),
            selected_anchor: self.selected_anchor,
            selected_lead: self.selected_lead,
            can_group: self.can_group(),
        }
    }

    fn can_group(&self) -> bool {
        !self.order_locked && self.selected_indices.len() >= 2
    }

    pub(crate) fn titles_changes(&self) -> u64 {
        self.titles_changes
    }

    fn touch(&mut self) {
        self.titles_changes += 1;
    }

    pub(crate) fn audio_changes(&self) -> u64 {
        self.audio_changes
    }

    pub(crate) fn selected_indices(&self) -> &[usize] {
        &self.selected_indices
    }

    pub(crate) fn titles(&self) -> &[Title] {
        &self.titles
    }

    pub(crate) fn title(&self, title_id: &str) -> Option<&Title> {
        self.titles.iter().find(|title| title.id() == title_id)
    }

    fn source_files_mut(&mut self) -> impl Iterator<Item = &mut Source> {
        self.titles.iter_mut().flat_map(Title::sources_mut)
    }

    pub(crate) fn sources_removed(&mut self, paths: &[PathBuf]) {
        for source in self.source_files_mut() {
            if paths.contains(&source.file.path) {
                source.file.status = AudioStatus::RemovedFinished;
            }
            source
                .companions
                .retain(|asset| !paths.contains(&asset.path));
        }
        self.touch();
    }

    pub(crate) fn attach_companions(
        &mut self,
        input_id: &str,
        assets: Vec<SupplementalProcessingAsset>,
    ) {
        if assets.is_empty() {
            return;
        }
        let Some(source) = self
            .source_files_mut()
            .find(|source| source.file.input_id == input_id)
        else {
            return;
        };
        source.companions = assets;
        self.touch();
    }

    pub(crate) fn selected_titles(&self) -> Vec<&Title> {
        self.selected_indices
            .iter()
            .filter_map(|index| self.titles.get(*index))
            .collect()
    }

    pub(crate) fn selected_files(&self) -> Vec<&AudioFile> {
        self.selected_titles()
            .into_iter()
            .map(Title::anchor)
            .collect()
    }

    pub(crate) fn source_paths(&self) -> HashSet<PathBuf> {
        self.titles
            .iter()
            .flat_map(Title::source_paths)
            .cloned()
            .collect()
    }

    pub(crate) fn source_ids(&self) -> HashSet<&str> {
        self.titles
            .iter()
            .flat_map(Title::files)
            .map(|file| file.input_id.as_str())
            .collect()
    }

    pub(crate) fn index_of(&self, title_id: &str) -> Option<usize> {
        self.titles.iter().position(|title| title.id() == title_id)
    }

    fn order_differs_from_import(&self) -> bool {
        if self.titles.len() <= 1 {
            return false;
        }
        let mut previous = None;
        for title in &self.titles {
            let Some(ordinal) = self.import_ordinal_by_path.get(&title.anchor().path) else {
                return false;
            };
            if previous.is_some_and(|previous| ordinal < previous) {
                return true;
            }
            previous = Some(ordinal);
        }
        false
    }

    pub(crate) fn set_notice(&mut self, notice: InputNotice) {
        self.notice = Some(notice);
        self.touch();
    }

    pub(crate) fn append_analyzed(
        &mut self,
        analyzed: Vec<AudioFile>,
        default_audio: &TitleAudioRequest,
    ) {
        self.touch();
        let mut seen = self.source_paths();
        let replace = self.titles.is_empty();
        let mut appended = Vec::new();
        for file in analyzed {
            if seen.insert(file.path.clone()) {
                appended.push(file);
            }
        }
        if !replace && appended.is_empty() {
            self.notice = Some(InputNotice::DuplicatesOnly);
            return;
        }

        if replace {
            self.import_ordinal_by_path.clear();
            self.next_import_ordinal = 0;
            self.sort_direction = SortDirection::None;
        }
        for file in appended {
            if !self.import_ordinal_by_path.contains_key(&file.path) {
                self.import_ordinal_by_path
                    .insert(file.path.clone(), self.next_import_ordinal);
                self.next_import_ordinal += 1;
            }
            self.titles.push(Title::new(file, default_audio.clone()));
        }
        if replace {
            let single_valid = self.titles.len() == 1 && self.titles[0].anchor().is_ready();
            self.selected_indices = if single_valid { vec![0] } else { Vec::new() };
            self.selected_anchor = single_valid.then_some(0);
            self.selected_lead = self.selected_anchor;
        }
        self.notice = None;
    }

    pub(crate) fn select_title(&mut self, title_id: &str, modifiers: SelectionModifiers) {
        let Some(index) = self.index_of(title_id) else {
            return;
        };
        if modifiers.range {
            self.selected_anchor = self.anchor_index();
        }
        self.select_file(index, modifiers);
    }

    fn anchor_index(&self) -> Option<usize> {
        let id = self
            .selected_anchor
            .and_then(|index| self.titles.get(index))
            .map(Title::id)?;
        self.index_of(id)
    }

    pub(crate) fn select_file(&mut self, index: usize, modifiers: SelectionModifiers) {
        if index >= self.titles.len() {
            return;
        }
        if modifiers.range {
            if let Some(anchor) = self.selected_anchor {
                let (start, end) = (anchor.min(index), anchor.max(index));
                self.selected_indices = (start..=end).collect();
                self.selected_lead = Some(index);
                return;
            }
        }
        if modifiers.multi {
            if let Some(position) = self.selected_indices.iter().position(|i| *i == index) {
                self.selected_indices.remove(position);
                self.selected_anchor = self.selected_indices.last().copied();
                self.selected_lead = self.selected_anchor;
            } else {
                self.selected_indices.push(index);
                self.selected_indices.sort_unstable();
                self.selected_anchor = Some(index);
                self.selected_lead = Some(index);
            }
            return;
        }
        self.selected_indices = vec![index];
        self.selected_anchor = Some(index);
        self.selected_lead = Some(index);
    }

    pub(crate) fn select_all(&mut self) {
        if self.titles.is_empty() {
            return;
        }
        self.selected_indices = (0..self.titles.len()).collect();
        self.selected_anchor = Some(0);
        self.selected_lead = Some(self.titles.len() - 1);
    }

    pub(crate) fn clear_selection(&mut self) {
        self.selected_indices.clear();
        self.selected_anchor = None;
        self.selected_lead = None;
    }

    fn reanchor(&mut self) {
        self.selected_indices.sort_unstable();
        let anchored = self
            .selected_anchor
            .is_some_and(|anchor| self.selected_indices.contains(&anchor));
        if !anchored {
            self.selected_anchor = self.selected_indices.last().copied();
        }
        let leaded = self
            .selected_lead
            .is_some_and(|lead| self.selected_indices.contains(&lead));
        if !leaded {
            self.selected_lead = self.selected_anchor;
        }
    }

    fn selected_ids(&self) -> (HashSet<String>, Option<String>) {
        let ids = self
            .selected_titles()
            .into_iter()
            .map(|title| title.id().to_string())
            .collect();
        let anchor = self
            .selected_anchor
            .and_then(|index| self.titles.get(index))
            .map(|title| title.id().to_string());
        (ids, anchor)
    }

    fn restore_selection(&mut self, ids: &HashSet<String>, anchor: Option<String>) {
        self.selected_indices = self
            .titles
            .iter()
            .enumerate()
            .filter(|(_, title)| ids.contains(title.id()))
            .map(|(index, _)| index)
            .collect();
        self.selected_anchor = match anchor {
            Some(anchor) => self
                .index_of(&anchor)
                .or_else(|| self.selected_indices.first().copied()),
            None => self.selected_indices.last().copied(),
        };
        self.selected_lead = self.selected_anchor;
    }

    pub(crate) fn remove_file(&mut self, index: usize) -> Vec<AudioFile> {
        if self.order_locked || index >= self.titles.len() {
            return Vec::new();
        }
        self.touch();
        let removed = self.titles.remove(index).source_files();
        for source in &removed {
            self.import_ordinal_by_path.remove(&source.path);
        }
        self.selected_indices = self
            .selected_indices
            .iter()
            .filter(|selected| **selected != index)
            .map(|selected| {
                if *selected > index {
                    selected - 1
                } else {
                    *selected
                }
            })
            .collect();
        let shift = |value: Option<usize>| match value {
            Some(pos) if pos > index => Some(pos - 1),
            Some(pos) if pos == index => None,
            other => other,
        };
        self.selected_anchor = shift(self.selected_anchor);
        self.selected_lead = shift(self.selected_lead);
        self.reanchor();
        removed
    }

    pub(crate) fn clear_all(&mut self) -> bool {
        if self.order_locked || self.titles.is_empty() {
            return false;
        }
        self.reset();
        true
    }

    pub(crate) fn reset(&mut self) {
        *self = Self {
            titles_changes: self.titles_changes + 1,
            ..Self::default()
        };
    }

    pub(crate) fn move_file(&mut self, index: usize, direction: MoveDirection) {
        if self.order_locked || index >= self.titles.len() {
            return;
        }
        let target = match direction {
            MoveDirection::Up if index > 0 => index - 1,
            MoveDirection::Down if index + 1 < self.titles.len() => index + 1,
            MoveDirection::Up | MoveDirection::Down => return,
        };
        self.touch();
        self.titles.swap(index, target);
        let swap = |value: usize| {
            if value == index {
                target
            } else if value == target {
                index
            } else {
                value
            }
        };
        self.selected_indices = self.selected_indices.iter().map(|i| swap(*i)).collect();
        self.selected_anchor = self.selected_anchor.map(swap);
        self.selected_lead = self.selected_lead.map(swap);
        self.reanchor();
        self.sort_direction = SortDirection::None;
    }

    pub(crate) fn reorder_files(&mut self, from: usize, to: usize) {
        let count = self.titles.len();
        if self.order_locked || from == to || from >= count || to >= count {
            return;
        }
        self.touch();
        let moved = self.titles.remove(from);
        self.titles.insert(to, moved);
        let remap = |index: usize| moved_index(index, from, to);
        self.selected_indices = self.selected_indices.iter().map(|i| remap(*i)).collect();
        self.selected_indices.sort_unstable();
        self.selected_anchor = self.selected_anchor.map(remap);
        self.selected_lead = self.selected_lead.map(remap);
        self.sort_direction = SortDirection::None;
    }

    pub(crate) fn toggle_sort(&mut self) {
        if self.order_locked || self.titles.len() <= 1 {
            return;
        }
        self.touch();
        let (ids, anchor) = self.selected_ids();
        let direction = if self.sort_direction == SortDirection::Ascending {
            SortDirection::Descending
        } else {
            SortDirection::Ascending
        };
        self.titles.sort_by(|left, right| {
            let ordering = natural_cmp(
                &basename(&left.anchor().path),
                &basename(&right.anchor().path),
            );
            if direction == SortDirection::Ascending {
                ordering
            } else {
                ordering.reverse()
            }
        });
        self.sort_direction = direction;
        self.restore_selection(&ids, anchor);
    }

    pub(crate) fn restore_import_order(&mut self) {
        if self.order_locked || self.titles.len() <= 1 {
            return;
        }
        if self.titles.iter().any(|title| {
            !self
                .import_ordinal_by_path
                .contains_key(&title.anchor().path)
        }) {
            return;
        }
        self.touch();
        let (ids, anchor) = self.selected_ids();
        let ordinals = &self.import_ordinal_by_path;
        self.titles
            .sort_by_key(|title| ordinals.get(&title.anchor().path).copied().unwrap_or(0));
        self.sort_direction = SortDirection::None;
        self.restore_selection(&ids, anchor);
    }

    pub(super) fn set_order_locked(&mut self, locked: bool) {
        if self.order_locked != locked {
            self.order_locked = locked;
            self.touch();
        }
    }

    pub(crate) fn group_selected(&mut self) -> bool {
        if !self.can_group() {
            return false;
        }
        let mut indices = self.selected_indices.clone();
        indices.sort_unstable();
        indices.retain(|index| *index < self.titles.len());
        let Some(&first) = indices.first() else {
            return false;
        };
        let mut selected: Vec<Title> = indices
            .iter()
            .rev()
            .map(|index| self.titles.remove(*index))
            .collect();
        selected.reverse();
        let Some(joined) = Title::joined(selected) else {
            return false;
        };
        self.touch();
        self.titles.insert(first, joined);
        self.selected_indices = vec![first];
        self.selected_anchor = Some(first);
        self.selected_lead = Some(first);
        self.sort_direction = SortDirection::None;
        true
    }

    pub(crate) fn ungroup(&mut self, title_id: &str) -> bool {
        if self.order_locked {
            return false;
        }
        let Some(index) = self.index_of(title_id) else {
            return false;
        };
        if !self.titles[index].is_grouped() {
            return false;
        }
        self.touch();
        let pieces = self.titles.remove(index).split();
        let count = pieces.len();
        self.titles.splice(index..index, pieces);
        self.selected_indices = (index..index + count).collect();
        self.selected_anchor = Some(index);
        self.selected_lead = Some(index + count - 1);
        true
    }

    pub(crate) fn reorder_sources(&mut self, title_id: &str, from: usize, to: usize) {
        if self.order_locked {
            return;
        }
        let Some(index) = self.index_of(title_id) else {
            return;
        };
        if self.titles[index].reorder(from, to) {
            self.touch();
        }
    }

    fn update_files(&mut self, path: &Path, mut apply: impl FnMut(&mut AudioFile)) {
        let mut changed = false;
        for source in self.source_files_mut() {
            if source.file.path == path {
                apply(&mut source.file);
                changed = true;
            }
        }
        if changed {
            self.touch();
        }
    }

    pub(crate) fn note_saved_names(&mut self, path: &Path, saved: &MetadataIntentPatch) {
        self.update_files(path, |file| {
            match &saved.title {
                Some(PatchOp::Set(title)) => file.set_tag_title(Some(title.clone())),
                Some(PatchOp::Clear) => file.set_tag_title(None),
                None => {}
            }
            match &saved.artist {
                Some(PatchOp::Set(artist)) => file.set_artist(Some(artist.clone())),
                Some(PatchOp::Clear) => file.set_artist(None),
                None => {}
            }
        });
    }

    pub(crate) fn note_tag_write(&mut self, path: &Path, rewrite: &Rewrite) {
        self.update_files(path, |file| {
            let Some(probed) = file.probed_mut() else {
                return;
            };
            probed.size = rewrite.after_bytes as f64;
            if probed.chapter_plan.source_fingerprint == rewrite.before {
                probed.chapter_plan.source_fingerprint = rewrite.after.clone();
            }
        });
    }

    pub(crate) fn choose_cue(&mut self, input_id: &str, choice: CueChoice) {
        if self.order_locked {
            return;
        }
        for source in self.source_files_mut() {
            if source.file.input_id != input_id {
                continue;
            }
            let Some(probed) = source.file.probed_mut() else {
                continue;
            };
            let Some(cue) = probed.cue_source.as_mut() else {
                continue;
            };
            if !cue.actions.contains(&choice) {
                continue;
            }
            match choice {
                CueChoice::ConfirmHundredths => cue.set_status(CueStatus::Ready),
                CueChoice::Ignore => {
                    cue.set_status(CueStatus::Ignored);
                    probed.chapter_plan.from_cue = false;
                    probed.chapter_plan.chapters = probed.chapters.clone();
                }
            }
        }
        self.touch();
    }

    pub(crate) fn set_audio_request(&mut self, title_id: &str, request: TitleAudioRequest) {
        if self.order_locked {
            return;
        }
        let Some(index) = self.index_of(title_id) else {
            return;
        };
        let was_required = self.titles[index].choose(request);
        self.audio_changes += 1;
        if was_required {
            self.touch();
        }
    }
}

fn basename(path: &Path) -> String {
    path.file_name()
        .map(|name| name.to_string_lossy().into_owned())
        .unwrap_or_else(|| path.to_string_lossy().into_owned())
}

#[cfg(test)]
#[path = "working_set_tests.rs"]
mod tests;
