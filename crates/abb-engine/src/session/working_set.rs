use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};

use crate::metadata_save::Rewrite;
use crate::AppErrorEnvelope;
use abb_media_pipeline::audio::{AudioFile, AudioStatus, TitleAudioRequest};
use abb_media_pipeline::metadata::{CueChoice, CueStatus, MetadataIntentPatch, PatchOp};
use abb_media_pipeline::natural_order::natural_cmp;
use abb_media_pipeline::output_artifact::SupplementalProcessingAsset;

use super::title::{Source, SourceSnapshot, Title, TitleSnapshot};
use super::title_status;
use super::title_totals::{list_totals, PreviewLength};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum SortDirection {
    #[default]
    None,
    Ascending,
    Descending,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct SelectionModifiers {
    pub multi: bool,
    pub range: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MoveDirection {
    Up,
    Down,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum InputNotice {
    OrderLocked,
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

#[derive(Debug, Clone, PartialEq)]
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

#[derive(Debug, Clone, PartialEq, Eq)]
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
    selected: HashSet<String>,
    selected_anchor: Option<String>,
    selected_lead: Option<String>,
    sort_direction: SortDirection,
    order_locked: bool,
    notice: Option<InputNotice>,
    import_ordinal_by_path: HashMap<PathBuf, u64>,
    next_import_ordinal: u64,
    titles_changes: u64,
    audio_changes: u64,
    clears: u64,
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
            selected_indices: self.selected_indices(),
            selected_anchor: self.index_of_selected(&self.selected_anchor),
            selected_lead: self.index_of_selected(&self.selected_lead),
            can_group: self.can_group(),
        }
    }

    fn can_group(&self) -> bool {
        !self.order_locked && self.selected.len() >= 2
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

    pub(crate) fn clears(&self) -> u64 {
        self.clears
    }

    pub(crate) fn selected_indices(&self) -> Vec<usize> {
        self.titles
            .iter()
            .enumerate()
            .filter(|(_, title)| self.selected.contains(title.id()))
            .map(|(index, _)| index)
            .collect()
    }

    fn index_of_selected(&self, id: &Option<String>) -> Option<usize> {
        id.as_deref().and_then(|id| self.index_of(id))
    }

    fn id_at(&self, index: usize) -> Option<String> {
        self.titles.get(index).map(|title| title.id().to_string())
    }

    fn select_only(&mut self, indices: std::ops::Range<usize>) {
        self.selected = indices.filter_map(|index| self.id_at(index)).collect();
    }

    fn mark(&mut self, anchor: usize, lead: usize) {
        self.selected_anchor = self.id_at(anchor);
        self.selected_lead = self.id_at(lead);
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
        self.titles
            .iter()
            .filter(|title| self.selected.contains(title.id()))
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
        let started_empty = self.titles.is_empty();
        let added = self.append(analyzed, default_audio);
        self.finish_append(started_empty, added);
    }

    pub(crate) fn append(
        &mut self,
        analyzed: Vec<AudioFile>,
        default_audio: &TitleAudioRequest,
    ) -> usize {
        if self.titles.is_empty() {
            self.import_ordinal_by_path.clear();
            self.next_import_ordinal = 0;
            self.sort_direction = SortDirection::None;
        }
        let before = self.titles.len();
        let mut seen = self.source_paths();
        for file in analyzed {
            if !seen.insert(file.path.clone()) {
                continue;
            }
            if !self.import_ordinal_by_path.contains_key(&file.path) {
                self.import_ordinal_by_path
                    .insert(file.path.clone(), self.next_import_ordinal);
                self.next_import_ordinal += 1;
            }
            self.titles.push(Title::new(file, default_audio.clone()));
        }
        let added = self.titles.len() - before;
        if added > 0 {
            self.sort_titles();
            self.notice = None;
            self.touch();
        }
        added
    }

    pub(crate) fn finish_append(&mut self, started_empty: bool, added: usize) {
        if added == 0 && !started_empty {
            self.set_notice(InputNotice::DuplicatesOnly);
        }
        let alone = started_empty && self.titles.len() == 1 && self.titles[0].anchor().is_ready();
        if alone && self.selected.is_empty() {
            self.select_only(0..1);
            self.mark(0, 0);
        }
    }

    pub(crate) fn select_title(&mut self, title_id: &str, modifiers: SelectionModifiers) {
        if let Some(index) = self.index_of(title_id) {
            self.select_file(index, modifiers);
        }
    }

    pub(crate) fn select_file(&mut self, index: usize, modifiers: SelectionModifiers) {
        let Some(id) = self.id_at(index) else {
            return;
        };
        if modifiers.range {
            if let Some(anchor) = self.index_of_selected(&self.selected_anchor) {
                self.select_only(anchor.min(index)..anchor.max(index) + 1);
                self.selected_lead = Some(id);
                return;
            }
        }
        if modifiers.multi {
            if self.selected.remove(&id) {
                self.selected_anchor = self.last_selected();
                self.selected_lead = self.selected_anchor.clone();
                return;
            }
        } else {
            self.selected.clear();
        }
        self.selected.insert(id);
        self.mark(index, index);
    }

    fn last_selected(&self) -> Option<String> {
        self.selected_titles()
            .last()
            .map(|title| title.id().to_string())
    }

    pub(crate) fn select_all(&mut self) {
        if self.titles.is_empty() {
            return;
        }
        self.select_only(0..self.titles.len());
        self.mark(0, self.titles.len() - 1);
    }

    pub(crate) fn clear_selection(&mut self) {
        self.selected.clear();
        self.selected_anchor = None;
        self.selected_lead = None;
    }

    fn reanchor(&mut self) {
        let selected =
            |id: &Option<String>| id.as_ref().is_some_and(|id| self.selected.contains(id));
        let (anchored, leaded) = (
            selected(&self.selected_anchor),
            selected(&self.selected_lead),
        );
        if !anchored {
            self.selected_anchor = self.last_selected();
        }
        if !leaded {
            self.selected_lead = self.selected_anchor.clone();
        }
    }

    pub(crate) fn remove_file(&mut self, index: usize) -> Vec<AudioFile> {
        if self.order_locked || index >= self.titles.len() {
            return Vec::new();
        }
        self.touch();
        let removed = self.titles.remove(index);
        self.selected.remove(removed.id());
        self.reanchor();
        let removed = removed.source_files();
        for source in &removed {
            self.import_ordinal_by_path.remove(&source.path);
        }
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
            clears: self.clears + 1,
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
        self.sort_direction = SortDirection::None;
    }

    pub(crate) fn toggle_sort(&mut self) {
        if self.order_locked || self.titles.len() <= 1 {
            return;
        }
        self.touch();
        self.sort_direction = if self.sort_direction == SortDirection::Ascending {
            SortDirection::Descending
        } else {
            SortDirection::Ascending
        };
        self.sort_titles();
    }

    fn sort_titles(&mut self) {
        let direction = self.sort_direction;
        if direction == SortDirection::None {
            return;
        }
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
        let ordinals = &self.import_ordinal_by_path;
        self.titles
            .sort_by_key(|title| ordinals.get(&title.anchor().path).copied().unwrap_or(0));
        self.sort_direction = SortDirection::None;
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
        let indices = self.selected_indices();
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
        self.select_only(first..first + 1);
        self.mark(first, first);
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
        self.select_only(index..index + count);
        self.mark(index, index + count - 1);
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
            probed.has_cover = true;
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
