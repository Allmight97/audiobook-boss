use abb_engine::remote_source::{
    AcquisitionJobState, AcquisitionSnapshot, RemoteLibrarySnapshot, RemoteUiIntent,
};
use gpui::{div, prelude::*, px, AnyElement, Context, SharedString};

use super::format::{bytes_label, progress_title_label};
use super::RemoteSourceModal;
use crate::theme::{color, Theme};
use crate::ui::{action_button, button, muted, progress_bar, Tone};

pub fn render_progress_card(
    job: &AcquisitionSnapshot,
    library: &RemoteLibrarySnapshot,
    theme: &Theme,
    cx: &Context<RemoteSourceModal>,
) -> AnyElement {
    let current_title = job
        .progress
        .current_title_id
        .as_deref()
        .and_then(|id| library.titles.iter().find(|title| title.title_id == id));
    let label = progress_title_label(&job.progress, current_title);
    let percent = format!("{}%", job.progress.percentage.round() as i32);
    let bytes = bytes_label(&job.progress).map(|text| muted(text, theme));
    let cancel = matches!(job.state, AcquisitionJobState::Running).then(|| {
        let job_id = job.job_id.clone();
        action_button(
            button(
                "remote-cancel-acquisition",
                "Cancel Acquisition",
                Tone::Danger,
                theme,
            ),
            true,
            cx.listener(move |view, _, _, cx| {
                view.dispatch_remote(
                    RemoteUiIntent::CancelAcquisition {
                        job_id: job_id.clone(),
                    },
                    cx,
                );
            }),
        )
    });
    div()
        .debug_selector(|| "remote-acquisition-progress".into())
        .flex()
        .flex_col()
        .gap(px(6.0))
        .p(px(10.0))
        .rounded(px(6.0))
        .border_1()
        .border_color(color(theme.border_primary))
        .bg(color(theme.bg_main))
        .child(progress_bar(
            "remote-progress-bar",
            job.progress.percentage / 100.0,
            "Acquisition progress",
            theme,
        ))
        .child(
            div()
                .flex()
                .flex_row()
                .items_center()
                .justify_between()
                .gap(px(8.0))
                .text_sm()
                .child(SharedString::from(label))
                .child(SharedString::from(percent)),
        )
        .children(bytes)
        .children(cancel.map(|button| div().flex().justify_end().child(button)))
        .into_any_element()
}
