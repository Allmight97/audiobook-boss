use abb_engine::remote_source::{
    AcquisitionHandoff, AcquisitionJobState, AcquisitionProgress, AcquisitionSnapshot, JobEnding,
    PdfHandoff, RemoteLibrarySnapshot, RemoteUiIntent, TitlesHandoff,
};
use abb_engine::session::SessionIntent;
use gpui::{div, prelude::*, px, AnyElement, App, Entity};

use super::job::Standing;
use super::line::{
    frame, mark, row, row_action, small, strong, working, RowAction, Working, COVER_SIZE,
    MARK_WIDTH,
};
use crate::link::SessionLink;
use crate::platform::REVEAL_ACTION;
use crate::theme::{color, Theme};
use crate::ui::cover_cache::{cover_thumb, CoverCache};
use crate::ui::{Segment, Tone};

const NAME: &str = "Audible download";

pub(super) fn standing(job: &AcquisitionSnapshot) -> Standing {
    let AcquisitionJobState::Done { ending } = &job.state else {
        return Standing::Running;
    };
    match ending {
        JobEnding::Failed
        | JobEnding::Handoff {
            handoff:
                AcquisitionHandoff::Titles(TitlesHandoff::Removed { .. })
                | AcquisitionHandoff::Pdf(PdfHandoff::NotSaved { .. }),
        } => Standing::Failed,
        JobEnding::Cancelled => Standing::Cancelled,
        JobEnding::Handoff { .. } if !job.diagnostics.is_empty() => Standing::Warned,
        JobEnding::Handoff { .. } => Standing::Done,
    }
}

fn activity(progress: &AcquisitionProgress) -> String {
    let step = progress.message.trim_end_matches('.');
    match progress.position.filter(|place| place.total > 1) {
        Some(place) => format!("{step} · {} of {}", place.index, place.total),
        None => step.to_string(),
    }
}

fn amount(progress: &AcquisitionProgress) -> String {
    let megabytes = |bytes: u64| bytes as f64 / (1024.0 * 1024.0);
    let percent = format!("{}%", progress.percentage.round());
    let total = progress.bytes_total.filter(|total| *total > 0);
    match (progress.bytes_downloaded.map(megabytes), total) {
        (Some(done), Some(total)) => {
            format!("{done:.1} of {:.1} MB · {percent}", megabytes(total))
        }
        (Some(done), None) => format!("{done:.1} MB · {percent}"),
        (None, _) => percent,
    }
}

fn segments(progress: &AcquisitionProgress, theme: &Theme) -> Vec<Segment> {
    let books = progress.position.map_or(1, |place| place.total.max(1));
    let finished = progress.percentage / 100.0 * books as f32;
    (0..books)
        .map(|book| Segment {
            fraction: (finished - book as f32).clamp(0.0, 1.0),
            fill: theme.progress_fill,
        })
        .collect()
}

fn cancel_button(link: &SessionLink, job: &AcquisitionSnapshot, theme: &Theme) -> AnyElement {
    let (link, job_id) = (link.clone(), job.job_id.clone());
    let action = RowAction {
        id: format!("{job_id}-cancel"),
        label: "Cancel",
        name: format!("Cancel {NAME}"),
        tone: Tone::Danger,
        selector: "cancel-download",
    };
    row_action(action, theme, move |_, _, cx| {
        let job_id = job_id.clone();
        let intent = RemoteUiIntent::CancelAcquisition { job_id };
        link.dispatch_session(SessionIntent::Remote { intent }, cx)
            .detach();
    })
}

fn reveal_button(
    link: &SessionLink,
    job: &AcquisitionSnapshot,
    theme: &Theme,
) -> Option<AnyElement> {
    let Some(AcquisitionHandoff::Pdf(PdfHandoff::Saved { path })) = job.state.handoff() else {
        return None;
    };
    let (link, path) = (link.clone(), path.clone());
    let action = RowAction {
        id: format!("{}-reveal", job.job_id),
        label: REVEAL_ACTION,
        name: format!("{REVEAL_ACTION}: {NAME}"),
        tone: Tone::Ghost,
        selector: "reveal-download",
    };
    Some(row_action(action, theme, move |_, _, cx| {
        if let Err(error) = crate::platform::reveal_path(&path) {
            link.refuse(error, cx);
        }
    }))
}

fn running_line(
    link: &SessionLink,
    covers: &Entity<CoverCache>,
    job: &AcquisitionSnapshot,
    library: &RemoteLibrarySnapshot,
    theme: &Theme,
    cx: &mut App,
) -> Vec<AnyElement> {
    let progress = &job.progress;
    let title = library
        .titles
        .iter()
        .find(|title| Some(&title.title_id) == progress.current_title_id.as_ref());
    let lead = match title {
        Some(title) => {
            let address = title.cover.as_deref();
            cover_thumb(covers, address, &title.title, COVER_SIZE, theme, cx)
        }
        None => mark(Standing::Running, theme).into_any_element(),
    };
    let line = working(
        Working {
            id: job.job_id.clone(),
            name: title.map_or_else(|| NAME.into(), |title| format!("{NAME}: {}", title.title)),
            activity: activity(progress),
            amount: amount(progress),
            percentage: progress.percentage,
            segments: segments(progress, theme),
        },
        theme,
    );
    let cancel =
        matches!(job.state, AcquisitionJobState::Running).then(|| cancel_button(link, job, theme));
    [lead, line].into_iter().chain(cancel).collect()
}

fn finished_line(link: &SessionLink, job: &AcquisitionSnapshot, theme: &Theme) -> Vec<AnyElement> {
    let standing = standing(job);
    let shade = match standing {
        Standing::Failed => theme.text_error,
        Standing::Warned => theme.text_warning,
        Standing::Running
        | Standing::Waiting
        | Standing::Done
        | Standing::Skipped
        | Standing::Cancelled => theme.text_secondary,
    };
    let ending = job.ending_line().unwrap_or_default();
    let line = div()
        .debug_selector(|| "download-outcome".into())
        .flex_1()
        .min_w(px(0.0))
        .flex()
        .flex_row()
        .items_baseline()
        .gap(px(9.0))
        .child(strong(NAME.into()).flex_none())
        .child(
            small(format!("{}-ending", job.job_id), ending, theme)
                .flex_1()
                .min_w(px(0.0))
                .text_color(color(shade)),
        );
    let marked = mark(standing, theme).into_any_element();
    [marked, line.into_any_element()]
        .into_iter()
        .chain(reveal_button(link, job, theme))
        .collect()
}

pub fn download_row(
    link: &SessionLink,
    covers: &Entity<CoverCache>,
    job: &AcquisitionSnapshot,
    theme: &Theme,
    cx: &mut App,
) -> AnyElement {
    let line = if job.state.is_done() {
        finished_line(link, job, theme)
    } else {
        let library = link.parts.remote_library.read(cx).value.clone();
        running_line(link, covers, job, &library, theme, cx)
    };
    let failed = standing(job) == Standing::Failed;
    frame(job.job_id.clone(), NAME.into(), failed, theme)
        .debug_selector(|| "download-row".into())
        .child(
            row()
                .child(div().w(px(MARK_WIDTH + 4.0)).flex_none())
                .children(line),
        )
        .into_any_element()
}

#[cfg(test)]
#[path = "download_tests.rs"]
pub(in crate::workspace) mod tests;
