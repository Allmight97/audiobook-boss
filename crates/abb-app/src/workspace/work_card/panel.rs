use std::collections::{HashMap, HashSet};
use std::path::Path;

use abb_engine::audio::AudioStatus;
use abb_engine::session::SessionIntent;
use abb_engine::work_runtime::OperationId;
use gpui::{
    div, prelude::*, px, AnyElement, Context, Entity, IntoElement, Render, Subscription, Window,
};

use super::download::download_row;
use super::job::{Job, Kind, Standing};
use super::rows::job_row;
use crate::link::SessionLink;
use crate::theme::{color, Theme};
use crate::ui::cover_cache::CoverCache;
use crate::ui::scroll::scroll_y;
use crate::ui::{muted, panel, said, section_header, styled_button, tinted_chip, Tone};
use crate::workspace::text::submission_news;

const LIST_HEIGHT: f32 = 232.0;

pub struct WorkPanel {
    link: SessionLink,
    covers: Entity<CoverCache>,
    opened: HashMap<OperationId, bool>,
    unfolded: HashSet<(OperationId, Standing)>,
    _subscriptions: Vec<Subscription>,
}

impl WorkPanel {
    pub fn new(
        link: SessionLink,
        covers: Entity<CoverCache>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let subscriptions = vec![
            cx.observe(&link.parts.output, |_, _, cx| cx.notify()),
            cx.observe(&link.parts.titles, |_, _, cx| cx.notify()),
            cx.observe(&link.parts.remote_acquisition, |_, _, cx| cx.notify()),
            cx.observe(&link.parts.remote_library, |_, _, cx| cx.notify()),
            cx.observe(&link.work, |_, _, cx| cx.notify()),
            cx.observe(&link.settings, |_, _, cx| cx.notify()),
            cx.observe(&covers, |_, _, cx| cx.notify()),
            cx.observe_window_appearance(window, |_, _, cx| cx.notify()),
        ];
        Self {
            link,
            covers,
            opened: HashMap::new(),
            unfolded: HashSet::new(),
            _subscriptions: subscriptions,
        }
    }

    pub(super) fn covers(&self) -> &Entity<CoverCache> {
        &self.covers
    }

    pub(super) fn is_open(&self, job: &Job<'_>) -> bool {
        let chosen = self.opened.get(&job.op.operation_id).copied();
        job.has_details() && chosen.unwrap_or_else(|| job.opens_by_itself())
    }

    pub(super) fn set_open(&mut self, job: OperationId, open: bool, cx: &mut Context<Self>) {
        self.opened.insert(job, open);
        cx.notify();
    }

    pub(super) fn is_unfolded(&self, job: &OperationId, standing: Standing) -> bool {
        self.unfolded.contains(&(job.clone(), standing))
    }

    pub(super) fn toggle_fold(
        &mut self,
        job: OperationId,
        standing: Standing,
        cx: &mut Context<Self>,
    ) {
        let fold = (job, standing);
        if !self.unfolded.remove(&fold) {
            self.unfolded.insert(fold);
        }
        cx.notify();
    }

    pub(super) fn cancel(
        &self,
        kind: Kind,
        job: OperationId,
        title: Option<String>,
        cx: &mut Context<Self>,
    ) {
        match kind {
            Kind::Preview => {
                let intent = SessionIntent::CancelPreview {
                    run_id: job.as_str().to_string(),
                    child_job_id: title,
                };
                self.link.dispatch_session(intent, cx).detach();
            }
            Kind::Export | Kind::Save => self.link.cancel_work_operation(job, title, cx),
        }
    }

    pub(super) fn reveal(&self, path: &str, cx: &mut Context<Self>) {
        if let Err(error) = crate::platform::reveal_path(Path::new(path)) {
            self.link.refuse(error, cx);
        }
    }

    fn header(
        &self,
        jobs: &[Job<'_>],
        downloading: bool,
        theme: &Theme,
        cx: &Context<Self>,
    ) -> AnyElement {
        let at_a_time = self.link.settings.read(cx).value.concurrency.effective;
        let can_start = self.link.parts.output.read(cx).value.can_submit;
        div()
            .flex()
            .flex_row()
            .items_center()
            .gap(px(8.0))
            .child(section_header("Work"))
            .children(count_chips(jobs, downloading, theme))
            .child(div().flex_1())
            .child(muted(format!("{at_a_time} at a time"), theme).flex_none())
            .child(
                styled_button(
                    "start-processing",
                    "Start Processing",
                    Tone::Primary,
                    can_start,
                    theme,
                )
                .debug_selector(move || {
                    if can_start {
                        "encode-enabled".into()
                    } else {
                        "encode-disabled".into()
                    }
                })
                .on_click(cx.listener(|view, _, _, cx| {
                    let submitted = view.link.dispatch_session(SessionIntent::Submit, cx);
                    submitted.detach();
                })),
            )
            .into_any_element()
    }

    fn news(&self, theme: &Theme, cx: &Context<Self>) -> Option<gpui::Div> {
        let output = &self.link.parts.output.read(cx).value;
        let news = submission_news(output.submission.as_ref()?)?;
        let tint = if news.refused {
            theme.text_error
        } else {
            theme.text_secondary
        };
        Some(
            div()
                .debug_selector(|| "submission-status".into())
                .text_sm()
                .text_color(color(tint))
                .child(said(news.text)),
        )
    }

    fn invitation(&self, theme: &Theme, cx: &Context<Self>) -> gpui::Div {
        let titles = &self.link.parts.titles.read(cx).value.titles;
        let ready = titles
            .iter()
            .filter(|title| matches!(title.anchor.status, AudioStatus::Ready(_)))
            .count();
        let text = match ready {
            0 => "Add a book to begin.".to_string(),
            1 => "1 title ready to export.".to_string(),
            _ => format!("{ready} titles ready to export."),
        };
        muted(text, theme).debug_selector(|| "work-invitation".into())
    }
}

fn count_chips(jobs: &[Job<'_>], downloading: bool, theme: &Theme) -> Vec<gpui::Div> {
    let working: Vec<_> = jobs.iter().filter(|job| !job.finished()).collect();
    let current = if working.is_empty() && !downloading {
        jobs.first().into_iter().collect()
    } else {
        working
    };
    let count = |standing| {
        let titles = current.iter().map(|job| job.titles(standing).len());
        Some(titles.sum::<usize>()).filter(|count| *count > 0)
    };
    let plural = |count| if count == 1 { "" } else { "s" };
    let failed = count(Standing::Failed)
        .map(|count| tinted_chip(format!("{count} failed"), theme.text_error));
    let warned = count(Standing::Warned).map(|count| {
        tinted_chip(
            format!("{count} warning{}", plural(count)),
            theme.text_warning,
        )
    });
    let running = count(Standing::Running).unwrap_or(0) + usize::from(downloading);
    let running =
        (running > 0).then(|| tinted_chip(format!("{running} running"), theme.text_muted));
    let waiting = count(Standing::Waiting)
        .map(|count| tinted_chip(format!("{count} waiting"), theme.text_muted));
    [failed, warned, running, waiting]
        .into_iter()
        .flatten()
        .collect()
}

impl Render for WorkPanel {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = Theme::for_appearance(window.appearance());
        let output = self.link.parts.output.read(cx).value.clone();
        let work = self.link.work.read(cx).value.clone();
        let jobs = Job::all(&output, &work);
        let news = self.news(theme, cx);
        let acquisition = self.link.parts.remote_acquisition.read(cx).value.clone();
        let download = acquisition.job.as_deref();
        let downloading = download.is_some_and(|job| !job.state.is_done());
        let quiet = jobs.is_empty() && news.is_none() && download.is_none();
        let mut rows: Vec<AnyElement> = jobs
            .iter()
            .map(|job| job_row(self, job, theme, cx))
            .collect();
        if let Some(job) = download {
            let place = if downloading {
                0
            } else {
                jobs.iter().take_while(|job| !job.finished()).count()
            };
            let row = download_row(&self.link, &self.covers, job, theme, cx);
            rows.insert(place, row);
        }
        panel(theme)
            .debug_selector(|| "work-card".into())
            .child(self.header(&jobs, downloading, theme, cx))
            .children(news)
            .children(quiet.then(|| self.invitation(theme, cx)))
            .children((!rows.is_empty()).then(|| {
                scroll_y(
                    "work-jobs",
                    div()
                        .flex()
                        .flex_col()
                        .gap(px(6.0))
                        .max_h(px(LIST_HEIGHT))
                        .children(rows),
                    theme,
                )
            }))
    }
}
