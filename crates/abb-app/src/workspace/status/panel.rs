use std::collections::HashSet;

use abb_engine::session::SessionIntent;
use abb_engine::work_runtime::OperationId;
use gpui::{div, prelude::*, px, Context, Entity, IntoElement, Render, Subscription, Window};

use super::{status_section, work_section};
use crate::link::SessionLink;
use crate::theme::Theme;
use crate::ui::base_text;
use crate::ui::cover_cache::CoverCache;

pub struct StatusAndWorkPanel {
    link: SessionLink,
    covers: Entity<CoverCache>,
    queue_expanded: bool,
    expanded_ops: HashSet<OperationId>,
    _subscriptions: Vec<Subscription>,
}

impl StatusAndWorkPanel {
    pub fn new(
        link: SessionLink,
        covers: Entity<CoverCache>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let parts = &link.parts;
        let subscriptions = vec![
            cx.observe(&parts.output, |_, _, cx| cx.notify()),
            cx.observe(&parts.metadata, |_, _, cx| cx.notify()),
            cx.observe(&link.work, |_, _, cx| cx.notify()),
            cx.observe(&link.settings, |_, _, cx| cx.notify()),
            cx.observe(&covers, |_, _, cx| cx.notify()),
            cx.observe_window_appearance(window, |_, _, cx| cx.notify()),
        ];
        Self {
            link,
            covers,
            queue_expanded: false,
            expanded_ops: HashSet::new(),
            _subscriptions: subscriptions,
        }
    }

    pub(super) fn covers(&self) -> &Entity<CoverCache> {
        &self.covers
    }

    pub(super) fn queue_expanded(&self) -> bool {
        self.queue_expanded
    }

    pub(super) fn toggle_queue(&mut self, cx: &mut Context<Self>) {
        self.queue_expanded = !self.queue_expanded;
        cx.notify();
    }

    pub(super) fn is_op_expanded(&self, id: &OperationId) -> bool {
        self.expanded_ops.contains(id)
    }

    pub(super) fn toggle_op(&mut self, id: OperationId, cx: &mut Context<Self>) {
        if !self.expanded_ops.remove(&id) {
            self.expanded_ops.insert(id);
        }
        cx.notify();
    }

    pub(super) fn dispatch(&self, intent: SessionIntent, cx: &mut Context<Self>) {
        self.link.dispatch_session(intent, cx).detach();
    }

    pub(super) fn cancel_work(
        &self,
        operation: OperationId,
        child: Option<String>,
        cx: &mut Context<Self>,
    ) {
        self.link.cancel_work_operation(operation, child, cx);
    }

    pub(super) fn cancel_preview(
        &self,
        run_id: String,
        child_job_id: Option<String>,
        cx: &mut Context<Self>,
    ) {
        self.dispatch(
            SessionIntent::CancelPreview {
                run_id,
                child_job_id,
            },
            cx,
        );
    }
}

impl Render for StatusAndWorkPanel {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = Theme::for_appearance(window.appearance());
        let output = self.link.parts.output.read(cx).value.clone();
        let metadata = &self.link.parts.metadata.read(cx).value;
        let cover = metadata.cover.image.clone();
        let cover_title = match metadata.tags.title.as_str() {
            "" => "the selected title".to_string(),
            title => title.to_string(),
        };
        let work = self.link.work.read(cx).value.clone();
        let settings = self.link.settings.read(cx).value.clone();
        base_text(div(), theme)
            .flex()
            .flex_col()
            .gap(px(12.0))
            .child(status_section::render(
                self,
                status_section::StatusInput {
                    output: &output,
                    work: &work,
                    settings: &settings,
                    cover_address: cover.as_deref(),
                    cover_title: &cover_title,
                },
                theme,
                cx,
            ))
            .child(work_section::render(self, &work, theme, cx))
    }
}
