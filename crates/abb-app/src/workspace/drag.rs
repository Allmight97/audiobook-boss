use gpui::{div, prelude::*, px, Context, IntoElement, Render, SharedString, Window};

use crate::theme::{color, Theme};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DraggedTitle {
    pub title_id: String,
    pub label: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DraggedSource {
    pub title_id: String,
    pub from: usize,
    pub label: String,
}

pub struct DragGhost {
    label: SharedString,
}

impl DragGhost {
    pub fn new(label: impl Into<SharedString>) -> Self {
        Self {
            label: label.into(),
        }
    }
}

impl Render for DragGhost {
    fn render(&mut self, window: &mut Window, _cx: &mut Context<Self>) -> impl IntoElement {
        let theme = Theme::for_appearance(window.appearance());
        div()
            .px(px(10.0))
            .py(px(6.0))
            .rounded(px(6.0))
            .border_1()
            .border_color(color(theme.border_focus))
            .bg(color(theme.bg_panel))
            .text_sm()
            .text_color(color(theme.text_primary))
            .shadow_md()
            .child(self.label.clone())
    }
}
