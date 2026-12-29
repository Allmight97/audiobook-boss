use super::super::title::Title;
use super::{GateBlock, SessionState};
use std::collections::HashSet;

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Removal {
    All,
    Titles(Vec<String>),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RemovalReview {
    request: Removal,
    list: u64,
    count: usize,
    edited: usize,
    edits: Vec<u64>,
}

impl RemovalReview {
    pub(crate) fn request(&self) -> Removal {
        self.request.clone()
    }

    pub fn edited_count(&self) -> usize {
        self.edited
    }

    pub fn count(&self) -> usize {
        self.count
    }
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) struct UnsavedEdits {
    title_id: String,
    revisions: Vec<u64>,
    typed: bool,
}

impl SessionState {
    fn unsaved_revisions(&self, title: &Title) -> Vec<u64> {
        title
            .source_paths()
            .filter_map(|path| Some((path, self.tags.pending(path)?.revision)))
            .filter(|(path, revision)| !self.writes.accepted(path, *revision))
            .map(|(_, revision)| revision)
            .collect()
    }

    pub(crate) fn edits_lost_by_quitting(&self) -> Vec<UnsavedEdits> {
        let in_an_export = |title: &Title| {
            self.tags
                .pending(&title.anchor().path)
                .is_some_and(|pending| self.exports.published_with(title.id(), &pending.patch))
        };
        self.working_set
            .titles()
            .iter()
            .filter_map(|title| {
                let typed = self.is_typed_into(&title.anchor().path);
                let mut revisions = self.unsaved_revisions(title);
                if !revisions.is_empty() && in_an_export(title) {
                    revisions.clear();
                }
                (typed || !revisions.is_empty()).then(|| UnsavedEdits {
                    title_id: title.id().to_string(),
                    revisions,
                    typed,
                })
            })
            .collect()
    }

    pub(crate) fn remove_titles(
        &mut self,
        request: Removal,
        consent: Option<&RemovalReview>,
    ) -> Result<Option<RemovalReview>, GateBlock> {
        self.gate()?;
        let targets = match &request {
            Removal::All => None,
            Removal::Titles(ids) => Some(ids.iter().map(String::as_str).collect::<HashSet<_>>()),
        };
        let mut indices = Vec::new();
        let mut edits = Vec::new();
        let mut edited = 0;
        for (index, title) in self.working_set.titles().iter().enumerate() {
            if targets
                .as_ref()
                .is_some_and(|ids| !ids.contains(title.id()))
            {
                continue;
            }
            indices.push(index);
            let unsaved = self.unsaved_revisions(title);
            edited += usize::from(!unsaved.is_empty());
            edits.extend(unsaved);
        }
        let review = RemovalReview {
            request,
            list: self.working_set.titles_changes(),
            count: indices.len(),
            edited,
            edits,
        };
        if consent.is_some_and(|approved| approved != &review) {
            return Err(GateBlock::Invalid(
                "The titles or edits changed. Review them and try removing again.".into(),
            ));
        }
        if !review.edits.is_empty() && consent.is_none() {
            return Ok(Some(review));
        }
        match review.request {
            Removal::All => {
                self.working_set.clear_all();
            }
            Removal::Titles(_) => {
                for index in indices.into_iter().rev() {
                    self.working_set.remove_file(index);
                }
            }
        }
        Ok(None)
    }
}
