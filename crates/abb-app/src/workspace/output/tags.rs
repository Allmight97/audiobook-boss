use abb_engine::session::{OutputSnapshot, SessionIntent, TagPreview};
use gpui::{div, prelude::*, px, AnyElement, Context, SharedString};

use super::panel::OutputAndTagsPanel;
use crate::theme::{color, Theme};
use crate::ui::{action_button, button, muted, section_header, Tone};

pub(super) fn left_tag_rows(tags: &TagPreview) -> [(&'static str, &str); 5] {
    [
        ("Title (Book Title)", tags.title.as_str()),
        ("Album (Book Title)", tags.album.as_str()),
        ("Artist (Author)", tags.artist.as_str()),
        ("Album Artist (Author)", tags.album_artist.as_str()),
        ("Composer (Narrator)", tags.composer.as_str()),
    ]
}

pub(super) fn right_tag_rows(tags: &TagPreview) -> [(&'static str, &str); 7] {
    [
        ("SERIES (Series)", tags.series.as_str()),
        ("SERIES-PART (Book #)", tags.series_part.as_str()),
        ("SERIES (Sub-series)", tags.subseries.as_str()),
        ("SERIES-PART (Sub-series #)", tags.subseries_part.as_str()),
        ("TSOA (Title Sort Order)", tags.album_sort.as_str()),
        ("©day (Publication Date)", tags.year.as_str()),
        ("TCON (Genre)", tags.genre.as_str()),
    ]
}

fn tag_column(rows: &[(&'static str, &str)], theme: &Theme) -> AnyElement {
    div()
        .flex_1()
        .min_w(px(0.0))
        .flex()
        .flex_col()
        .gap(px(4.0))
        .children(rows.iter().map(|(label, value)| {
            div()
                .flex()
                .flex_row()
                .gap(px(8.0))
                .child(div().w(px(164.0)).child(muted(*label, theme)))
                .child(
                    div()
                        .flex_1()
                        .min_w(px(0.0))
                        .overflow_hidden()
                        .text_ellipsis()
                        .text_sm()
                        .text_color(color(theme.text_primary))
                        .child(SharedString::from(if value.is_empty() {
                            "—".to_string()
                        } else {
                            (*value).to_string()
                        })),
                )
        }))
        .into_any_element()
}

pub(super) fn render(
    tags: &TagPreview,
    output: &OutputSnapshot,
    has_titles: bool,
    theme: &Theme,
    cx: &Context<OutputAndTagsPanel>,
) -> AnyElement {
    let preview_active = output
        .preview_run
        .as_ref()
        .is_some_and(|run| !run.operation.state.is_finished());
    let can_preview = has_titles && !output.submission_in_progress && !preview_active;
    let preview_id = output
        .preview_run
        .as_ref()
        .map(|run| run.operation.operation_id.as_str().to_string());
    let cancel_preview = preview_active.then(|| {
        let run_id = preview_id.clone();
        action_button(
            button(
                "cancel-preview-inline",
                "Cancel Preview",
                Tone::Danger,
                theme,
            )
            .debug_selector(|| "cancel-preview-inline".into()),
            true,
            cx.listener(move |view, _, _, cx| {
                if let Some(run_id) = run_id.clone() {
                    view.dispatch(
                        SessionIntent::CancelPreview {
                            run_id,
                            child_job_id: None,
                        },
                        cx,
                    );
                }
            }),
        )
    });
    let left = left_tag_rows(tags);
    let right = right_tag_rows(tags);
    div()
        .debug_selector(|| "tags-preview".into())
        .flex()
        .flex_col()
        .gap(px(8.0))
        .child(
            div()
                .flex()
                .flex_row()
                .items_center()
                .justify_between()
                .gap(px(8.0))
                .child(section_header("Tags Preview"))
                .child(
                    div()
                        .flex()
                        .flex_row()
                        .items_center()
                        .gap(px(6.0))
                        .child(action_button(
                            button("preview-audio", "Preview Audio", Tone::Primary, theme)
                                .debug_selector(|| "preview-audio".into()),
                            can_preview,
                            cx.listener(|view, _, _, cx| view.dispatch(SessionIntent::Preview, cx)),
                        ))
                        .children(cancel_preview),
                ),
        )
        .child(
            div()
                .flex()
                .flex_row()
                .gap(px(16.0))
                .child(tag_column(&left, theme))
                .child(tag_column(&right, theme)),
        )
        .into_any_element()
}
