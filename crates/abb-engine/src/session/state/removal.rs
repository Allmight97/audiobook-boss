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

impl SessionState {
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
            let before = edits.len();
            for path in title.source_paths() {
                if let Some(pending) = self.tags.pending(path) {
                    if !self.writes.accepted(path, pending.revision) {
                        edits.push(pending.revision);
                    }
                }
            }
            edited += usize::from(edits.len() > before);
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
