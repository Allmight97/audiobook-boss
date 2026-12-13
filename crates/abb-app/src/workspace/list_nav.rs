use abb_engine::session::{SelectionModifiers, SelectionSnapshot, SessionIntent};
use gpui::{Context, Window};

use super::WorkspaceView;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NavTarget {
    Prev,
    Next,
    First,
    Last,
}

pub fn target_index(
    count: usize,
    selection: &SelectionSnapshot,
    target: NavTarget,
) -> Option<usize> {
    if count == 0 {
        return None;
    }
    let current = selection
        .selected_lead
        .or(selection.selected_anchor)
        .or_else(|| selection.selected_indices.last().copied());
    let index = match target {
        NavTarget::First => 0,
        NavTarget::Last => count - 1,
        NavTarget::Next => match current {
            Some(index) => (index + 1).min(count - 1),
            None => 0,
        },
        NavTarget::Prev => match current {
            Some(index) => index.saturating_sub(1),
            None => count - 1,
        },
    };
    Some(index)
}

impl WorkspaceView {
    pub fn navigate_list(
        &mut self,
        target: NavTarget,
        range: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let count = self.link.parts.titles.read(cx).value.titles.len();
        let selection = self.link.parts.selection.read(cx).value.clone();
        let Some(index) = target_index(count, &selection, target) else {
            return;
        };
        let modifiers = SelectionModifiers {
            multi: false,
            range,
        };
        self.file_list_state.scroll_to_reveal_item(index);
        self.select_title(index, modifiers, window, cx);
    }

    pub fn remove_selected_titles(&mut self, cx: &mut Context<Self>) {
        let titles = self.link.parts.titles.read(cx).value.clone();
        if titles.order_locked {
            return;
        }
        let mut indices = self
            .link
            .parts
            .selection
            .read(cx)
            .value
            .selected_indices
            .clone();
        indices.sort_unstable();
        indices.dedup();
        for index in indices.into_iter().rev() {
            if let Some(title) = titles.titles.get(index) {
                self.dispatch(
                    SessionIntent::RemoveFile {
                        input_id: title.anchor.input_id.clone(),
                    },
                    cx,
                );
            }
        }
    }

    pub fn clear_title_selection(&mut self, cx: &mut Context<Self>) {
        self.dispatch(SessionIntent::ClearSelection, cx);
    }

    pub fn reorder_title(&mut self, title_id: String, to: usize, cx: &mut Context<Self>) {
        let titles = self.link.parts.titles.read(cx).value.clone();
        if titles.order_locked {
            return;
        }
        let already = titles
            .titles
            .get(to)
            .is_some_and(|title| title.anchor.input_id == title_id);
        if already {
            return;
        }
        self.dispatch(SessionIntent::ReorderFiles { title_id, to }, cx);
    }

    pub fn reorder_source(
        &mut self,
        title_id: String,
        from: usize,
        to: usize,
        cx: &mut Context<Self>,
    ) {
        if from == to || self.link.parts.titles.read(cx).value.order_locked {
            return;
        }
        self.dispatch(SessionIntent::ReorderSources { title_id, from, to }, cx);
    }
}

#[cfg(test)]
#[path = "list_nav_tests.rs"]
mod tests;
