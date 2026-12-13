mod rows;
mod sections;

use abb_engine::output_artifact::CollisionPolicy;
use abb_engine::session::SessionIntent;
use gpui::{
    div, prelude::*, px, Context, ExternalPaths, IntoElement, PathPromptOptions, Render,
    Subscription, Window,
};

use crate::link::SessionLink;
use crate::theme::{color, Theme};

pub use rows::{
    format_duration, notice_text, submission_text, title_rows, work_rows, TitleRow, WorkRow,
};

pub const IMPORT_PROMPT: &str = "Import Audio Files or Folders";
pub const OUTPUT_PROMPT: &str = "Choose Output Folder";

pub struct TracerView {
    link: SessionLink,
    _subscriptions: Vec<Subscription>,
}

fn path_strings(paths: &[std::path::PathBuf]) -> Vec<String> {
    paths
        .iter()
        .map(|path| path.to_string_lossy().into_owned())
        .collect()
}

impl TracerView {
    pub fn new(link: SessionLink, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let subscriptions = vec![
            cx.observe(&link.parts.titles, |_, _, cx| cx.notify()),
            cx.observe(&link.parts.output, |_, _, cx| cx.notify()),
            cx.observe(&link.work, |_, _, cx| cx.notify()),
            cx.observe(&link.notices, |_, _, cx| cx.notify()),
            cx.observe_window_appearance(window, |_, _, cx| cx.notify()),
        ];
        Self {
            link,
            _subscriptions: subscriptions,
        }
    }

    pub fn import_paths(&self, paths: &[std::path::PathBuf], cx: &mut Context<Self>) {
        if paths.is_empty() {
            return;
        }
        let paths = path_strings(paths);
        self.link
            .dispatch_session(SessionIntent::Import { paths }, cx)
            .detach();
    }

    fn pick_imports(&mut self, cx: &mut Context<Self>) {
        let picked = cx.prompt_for_paths(PathPromptOptions {
            files: true,
            directories: true,
            multiple: true,
            prompt: Some(IMPORT_PROMPT.into()),
        });
        cx.spawn(async move |view, cx| {
            let paths = match picked.await {
                Ok(Ok(Some(paths))) => paths,
                Ok(Ok(None)) | Err(_) => return,
                Ok(Err(error)) => {
                    let refused = view.update(cx, |view, cx| {
                        view.link
                            .refuse(format!("The file picker did not open: {error}"), cx);
                    });
                    if refused.is_err() {
                        log::warn!("The file picker did not open: {error}");
                    }
                    return;
                }
            };
            let imported = view.update(cx, |view, cx| view.import_paths(&paths, cx));
            if imported.is_err() {
                log::warn!("Picked files arrived after the window closed");
            }
        })
        .detach();
    }

    fn pick_output_directory(&mut self, cx: &mut Context<Self>) {
        let picked = cx.prompt_for_paths(PathPromptOptions {
            files: false,
            directories: true,
            multiple: false,
            prompt: Some(OUTPUT_PROMPT.into()),
        });
        cx.spawn(async move |view, cx| {
            let Some(directory) = (match picked.await {
                Ok(Ok(Some(paths))) => paths.into_iter().next(),
                Ok(Ok(None)) | Err(_) => return,
                Ok(Err(error)) => {
                    let refused = view.update(cx, |view, cx| {
                        view.link
                            .refuse(format!("The folder picker did not open: {error}"), cx);
                    });
                    if refused.is_err() {
                        log::warn!("The folder picker did not open: {error}");
                    }
                    return;
                }
            }) else {
                return;
            };
            let directory = directory.to_string_lossy().into_owned();
            let applied = view.update(cx, |view, cx| {
                view.link
                    .dispatch_session(SessionIntent::SetOutputDirectory { directory }, cx)
                    .detach();
            });
            if applied.is_err() {
                log::warn!("Picked output folder arrived after the window closed");
            }
        })
        .detach();
    }

    fn resolve_collision(
        &mut self,
        review_id: u64,
        policy: CollisionPolicy,
        cx: &mut Context<Self>,
    ) {
        self.link
            .dispatch_session(
                SessionIntent::ChooseCollisionPolicy { review_id, policy },
                cx,
            )
            .detach();
    }

    fn cancel_collision(&mut self, review_id: u64, cx: &mut Context<Self>) {
        self.link
            .dispatch_session(SessionIntent::CancelCollisionReview { review_id }, cx)
            .detach();
    }

    fn encode(&mut self, cx: &mut Context<Self>) {
        self.link
            .dispatch_session(SessionIntent::Submit, cx)
            .detach();
    }
}

impl Render for TracerView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = Theme::for_appearance(window.appearance());
        let titles = &self.link.parts.titles.read(cx).value;
        let rows = title_rows(titles);
        let notice = titles.notice.as_ref().map(notice_text);
        let output = &self.link.parts.output.read(cx).value;
        let output_dir = output.directory.clone();
        let submission = output.submission.as_ref().map(submission_text);
        let collision = output.collision_review.clone();
        let work = work_rows(&self.link.work.read(cx).value);
        let notices = self.link.notices.read(cx).clone();
        div()
            .id("tracer")
            .size_full()
            .flex()
            .flex_col()
            .gap(px(12.0))
            .p(px(16.0))
            .bg(color(theme.bg_main))
            .text_color(color(theme.text_primary))
            .on_drop(cx.listener(|view, paths: &ExternalPaths, _, cx| {
                view.import_paths(paths.paths(), cx);
            }))
            .children(sections::quit_reminder(theme, notices.quit_reminder))
            .children(sections::refusal(theme, notices.refusal, cx))
            .child(sections::toolbar(
                theme,
                !rows.is_empty(),
                output_dir.as_deref(),
                cx,
            ))
            .children(submission.map(|text| sections::submission_status(theme, text)))
            .children(sections::collision_review(theme, collision, cx))
            .children(notice.map(|text| sections::input_notice(theme, text)))
            .child(sections::title_list(theme, rows))
            .child(sections::work_center(theme, work, cx))
    }
}

#[cfg(test)]
#[path = "tracer_view_tests.rs"]
mod tests;
