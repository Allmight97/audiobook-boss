use abb_engine::work_runtime::ChildJobSnapshot;
use gpui::{div, prelude::*, px, AnyElement, Context, Div, FontWeight, SharedString};

use super::job::{can_cancel, notes, stage_text, Job, Standing};
use super::line::{
    frame, mark, row, row_action, small, strong, tint, working, RowAction, Working, COVER_SIZE,
    MARK_WIDTH,
};
use super::panel::WorkPanel;
use super::timing::percent_and_time_left;
use crate::platform::REVEAL_ACTION;
use crate::theme::{color, Theme};
use crate::ui::cover_cache::cover_thumb;
use crate::ui::{
    action_button, button, compact, icon_button, muted, progress_bar, said_for, Segment, Tone,
    LABEL_TEXT,
};

fn key(job: &Job<'_>, part: &str) -> String {
    format!("{}-{part}", job.op.operation_id.as_str())
}

fn segments(job: &Job<'_>, theme: &Theme) -> Vec<Segment> {
    if job.op.children.len() < 2 {
        return vec![Segment {
            fraction: job.op.progress.percentage / 100.0,
            fill: theme.progress_fill,
        }];
    }
    let titles = job.op.children.iter();
    titles
        .map(|title| {
            let standing = Standing::of(title);
            Segment {
                fraction: title.progress.percentage / 100.0,
                fill: tint(standing, theme),
            }
        })
        .collect()
}

fn cancel_button(
    job: &Job<'_>,
    title: Option<&ChildJobSnapshot>,
    theme: &Theme,
    cx: &Context<WorkPanel>,
) -> AnyElement {
    let (id, label, name) = match title {
        Some(title) => (
            key(job, &format!("cancel-{}", title.child_job_id)),
            "Cancel",
            format!("Cancel {}", title.label),
        ),
        None if job.op.children.len() > 1 => (
            key(job, "cancel"),
            "Cancel All",
            format!("Cancel All in {}", job.name()),
        ),
        None => (
            key(job, "cancel"),
            "Cancel",
            format!("Cancel {}", job.name()),
        ),
    };
    let selector = if title.is_some() {
        "cancel-title"
    } else {
        "cancel-work"
    };
    let (kind, op_id) = (job.kind, job.op.operation_id.clone());
    let title_id = title.map(|title| title.child_job_id.clone());
    let action = RowAction {
        id,
        label,
        name,
        tone: Tone::Danger,
        selector,
    };
    let press = cx.listener(move |view, _, _, cx| {
        view.cancel(kind, op_id.clone(), title_id.clone(), cx);
    });
    row_action(action, theme, press)
}

fn reveal_button(
    job: &Job<'_>,
    title: &ChildJobSnapshot,
    theme: &Theme,
    cx: &Context<WorkPanel>,
) -> Option<AnyElement> {
    let path = title.status.output_path()?.to_string();
    let action = RowAction {
        id: key(job, &format!("reveal-{}", title.child_job_id)),
        label: REVEAL_ACTION,
        name: format!("{REVEAL_ACTION}: {}", title.label),
        tone: Tone::Ghost,
        selector: "reveal-title",
    };
    let press = cx.listener(move |view, _, _, cx| view.reveal(&path, cx));
    Some(row_action(action, theme, press))
}

fn title_action(
    job: &Job<'_>,
    title: &ChildJobSnapshot,
    theme: &Theme,
    cx: &Context<WorkPanel>,
) -> Option<AnyElement> {
    if can_cancel(title) {
        return Some(cancel_button(job, Some(title), theme, cx));
    }
    reveal_button(job, title, theme, cx)
}

fn note_lines(job: &Job<'_>, title: &ChildJobSnapshot, theme: &Theme) -> Vec<Div> {
    let lines = notes(title).into_iter().enumerate();
    lines
        .map(|(index, note)| {
            let id = key(job, &format!("{}-note-{index}", title.child_job_id));
            div()
                .debug_selector(move || {
                    if note.warns {
                        "title-warning".into()
                    } else {
                        "title-note".into()
                    }
                })
                .text_size(px(LABEL_TEXT))
                .text_color(color(theme.text_secondary))
                .child(said_for(SharedString::from(id), note.text))
        })
        .collect()
}

fn standing_text(job: &Job<'_>, title: &ChildJobSnapshot, theme: &Theme) -> Div {
    let standing = Standing::of(title);
    let text_color = match standing {
        Standing::Failed | Standing::Warned => tint(standing, theme),
        Standing::Running
        | Standing::Waiting
        | Standing::Done
        | Standing::Skipped
        | Standing::Cancelled => theme.text_secondary,
    };
    let id = key(job, &format!("{}-standing", title.child_job_id));
    let text = if title.status.cancel_requested() {
        stage_text(title).to_string()
    } else {
        standing.text(job.kind)
    };
    div()
        .text_size(px(LABEL_TEXT))
        .font_weight(FontWeight::SEMIBOLD)
        .text_color(color(text_color))
        .child(said_for(SharedString::from(id), text))
}

fn title_progress(job: &Job<'_>, title: &ChildJobSnapshot, theme: &Theme) -> Div {
    let text = |part: &str, text: String| {
        small(
            key(job, &format!("{}-{part}", title.child_job_id)),
            text,
            theme,
        )
    };
    row()
        .child(text("stage", stage_text(title).to_string()).w(px(72.0)))
        .child(div().flex_1().child(progress_bar(
            SharedString::from(key(job, &format!("{}-progress", title.child_job_id))),
            title.progress.percentage / 100.0,
            format!("{} progress", title.label),
            theme,
        )))
        .child(text("left", percent_and_time_left(&title.progress)).w(px(104.0)))
}

fn title_row(
    job: &Job<'_>,
    title: &ChildJobSnapshot,
    theme: &Theme,
    cx: &Context<WorkPanel>,
) -> AnyElement {
    let standing = Standing::of(title);
    let body = if standing == Standing::Running {
        title_progress(job, title, theme)
    } else {
        div()
            .flex()
            .flex_row()
            .flex_wrap()
            .items_baseline()
            .gap_x(px(8.0))
            .child(standing_text(job, title, theme))
            .children(note_lines(job, title, theme))
    };
    row()
        .id(SharedString::from(title.child_job_id.clone()))
        .flex_none()
        .debug_selector(|| "title-progress-row".into())
        .child(mark(standing, theme))
        .child(
            div()
                .w(px(170.0))
                .flex_none()
                .child(strong(title.label.clone())),
        )
        .child(body.flex_1().min_w(px(0.0)))
        .children(title_action(job, title, theme, cx))
        .into_any_element()
}

fn fold_row(
    job: &Job<'_>,
    standing: Standing,
    titles: &[&ChildJobSnapshot],
    unfolded: bool,
    theme: &Theme,
    cx: &Context<WorkPanel>,
) -> AnyElement {
    let count = standing.count_text(titles.len(), job.kind);
    let names: Vec<&str> = titles.iter().map(|title| title.label.as_str()).collect();
    let verb = if unfolded { "Hide" } else { "Show" };
    let op_id = job.op.operation_id.clone();
    let id = key(job, &format!("fold-{standing:?}"));
    row()
        .flex_none()
        .debug_selector(|| "folded-titles".into())
        .child(mark(standing, theme))
        .child(div().w(px(170.0)).flex_none().child(strong(count.clone())))
        .child(
            muted(names.join(", "), theme)
                .flex_1()
                .min_w(px(0.0))
                .truncate(),
        )
        .child(action_button(
            compact(button(SharedString::from(id), verb, Tone::Ghost, theme))
                .accessibility_label(format!("{verb} {count} of {}", job.name()))
                .aria_expanded(unfolded)
                .debug_selector(|| "toggle-fold".into()),
            true,
            cx.listener(move |view, _, _, cx| view.toggle_fold(op_id.clone(), standing, cx)),
        ))
        .into_any_element()
}

fn details(view: &WorkPanel, job: &Job<'_>, theme: &Theme, cx: &Context<WorkPanel>) -> AnyElement {
    let list = div()
        .debug_selector(|| "work-details".into())
        .flex()
        .flex_col()
        .gap(px(2.0));
    if let Some(only) = job.only_title() {
        return list
            .pl(px(MARK_WIDTH + 12.0 + MARK_WIDTH + 8.0))
            .children(note_lines(job, only, theme))
            .into_any_element();
    }
    let mut rows = Vec::new();
    for standing in Standing::SHOWN_IN_ORDER {
        let titles = job.titles(standing);
        let folded = standing.folds() && titles.len() > 1;
        let unfolded = folded && view.is_unfolded(&job.op.operation_id, standing);
        if folded {
            rows.push(fold_row(job, standing, &titles, unfolded, theme, cx));
        }
        if !folded || unfolded {
            rows.extend(titles.iter().map(|title| title_row(job, title, theme, cx)));
        }
    }
    list.pl(px(MARK_WIDTH + 12.0))
        .children(rows)
        .into_any_element()
}

fn disclosure(job: &Job<'_>, open: bool, theme: &Theme, cx: &Context<WorkPanel>) -> AnyElement {
    let slot = div().w(px(MARK_WIDTH + 4.0)).flex_none();
    if !job.has_details() {
        return slot.into_any_element();
    }
    let op_id = job.op.operation_id.clone();
    let verb = if open { "Hide" } else { "Show" };
    slot.child(action_button(
        compact(icon_button(
            SharedString::from(key(job, "details")),
            if open { "▾" } else { "▸" },
            format!("{verb} details of {}", job.name()),
            Tone::Ghost,
            theme,
        ))
        .w_full()
        .px(px(0.0))
        .aria_expanded(open)
        .debug_selector(|| "work-details-toggle".into()),
        true,
        cx.listener(move |view, _, _, cx| view.set_open(op_id.clone(), !open, cx)),
    ))
    .into_any_element()
}

fn working_line(
    view: &WorkPanel,
    job: &Job<'_>,
    theme: &Theme,
    cx: &mut Context<WorkPanel>,
) -> Vec<AnyElement> {
    let cover = job.cover.as_ref().map(|cover| {
        let (address, title) = (Some(cover.address.as_str()), cover.title.as_str());
        cover_thumb(view.covers(), address, title, COVER_SIZE, theme, cx)
    });
    let lead = cover.unwrap_or_else(|| mark(Standing::Running, theme).into_any_element());
    let overall = working(
        Working {
            id: job.op.operation_id.as_str().to_owned(),
            name: job.name(),
            activity: job.activity(),
            amount: percent_and_time_left(&job.op.progress),
            percentage: job.op.progress.percentage,
            segments: segments(job, theme),
        },
        theme,
    );
    let cancel = job
        .op
        .cancellable
        .then(|| cancel_button(job, None, theme, cx));
    [lead, overall].into_iter().chain(cancel).collect()
}

fn finished_line(job: &Job<'_>, theme: &Theme, cx: &Context<WorkPanel>) -> Vec<AnyElement> {
    let outcome = job.outcome();
    let worst = Standing::SHOWN_IN_ORDER
        .into_iter()
        .find(|standing| outcome.iter().any(|(shown, _)| shown == standing))
        .unwrap_or(Standing::Done);
    let summary = outcome
        .into_iter()
        .map(|(standing, text)| {
            let tinted = matches!(standing, Standing::Failed | Standing::Warned);
            let shade = if tinted {
                tint(standing, theme)
            } else {
                theme.text_secondary
            };
            (text, shade)
        })
        .chain(job.time_taken().map(|text| (text, theme.text_muted)))
        .enumerate()
        .map(|(index, (text, shade))| {
            let text = if index == 0 {
                text
            } else {
                format!("· {text}")
            };
            small(key(job, &format!("outcome-{index}")), text, theme).text_color(color(shade))
        });
    let line = div()
        .debug_selector(|| "work-outcome".into())
        .flex_1()
        .min_w(px(0.0))
        .flex()
        .flex_row()
        .items_baseline()
        .gap(px(5.0))
        .child(strong(job.name()).mr(px(4.0)))
        .children(summary);
    let reveal = job
        .only_title()
        .and_then(|title| reveal_button(job, title, theme, cx));
    [
        mark(worst, theme).into_any_element(),
        line.into_any_element(),
    ]
    .into_iter()
    .chain(reveal)
    .collect()
}

pub(super) fn job_row(
    view: &WorkPanel,
    job: &Job<'_>,
    theme: &Theme,
    cx: &mut Context<WorkPanel>,
) -> AnyElement {
    let open = view.is_open(job);
    let failed = !job.titles(Standing::Failed).is_empty();
    let line = if job.finished() {
        finished_line(job, theme, cx)
    } else {
        working_line(view, job, theme, cx)
    };
    frame(
        job.op.operation_id.as_str().to_owned(),
        job.name(),
        failed,
        theme,
    )
    .debug_selector(|| "work-row".into())
    .child(row().child(disclosure(job, open, theme, cx)).children(line))
    .children(open.then(|| details(view, job, theme, cx)))
    .into_any_element()
}
