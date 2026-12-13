use abb_engine::session::{OutputSnapshot, SessionIntent, TagPreview};
use gpui::{div, prelude::*, px, AnyElement, Context, SharedString};

use super::panel::OutputAndTagsPanel;
use crate::theme::{color, Theme};
use crate::ui::{action_button, button, compact, muted, section_header, Tone, LABEL_TEXT};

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

pub(super) fn summary_tag_rows(tags: &TagPreview) -> [(&'static str, &str); 7] {
    [
        ("Title", tags.title.as_str()),
        ("Author", tags.artist.as_str()),
        ("Narrator", tags.composer.as_str()),
        ("Series", tags.series.as_str()),
        ("Book #", tags.series_part.as_str()),
        ("Genre", tags.genre.as_str()),
        ("Year", tags.year.as_str()),
    ]
}

fn tag_table(rows: Vec<(&'static str, &str)>, label_width: f32, theme: &Theme) -> AnyElement {
    div()
        .debug_selector(|| "tag-table".into())
        .flex()
        .flex_col()
        .py(px(4.0))
        .rounded(px(6.0))
        .bg(color(theme.bg_input))
        .children(rows.into_iter().map(|(label, value)| {
            div()
                .flex()
                .flex_row()
                .items_center()
                .gap(px(8.0))
                .px(px(10.0))
                .py(px(2.0))
                .child(
                    div()
                        .w(px(label_width))
                        .flex_none()
                        .overflow_hidden()
                        .whitespace_nowrap()
                        .text_ellipsis()
                        .child(muted(label, theme)),
                )
                .child(
                    div()
                        .flex_1()
                        .min_w(px(0.0))
                        .overflow_hidden()
                        .whitespace_nowrap()
                        .text_ellipsis()
                        .text_size(px(LABEL_TEXT))
                        .text_color(color(theme.text_primary))
                        .child(SharedString::from(if value.is_empty() {
                            "—".to_string()
                        } else {
                            value.to_string()
                        })),
                )
        }))
        .into_any_element()
}

pub(super) fn render(
    view: &OutputAndTagsPanel,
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
            compact(button(
                "cancel-preview-inline",
                "Cancel Preview",
                Tone::Danger,
                theme,
            ))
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
    let show_all = view.show_all_tags;
    let (rows, label_width): (Vec<(&'static str, &str)>, f32) = if show_all {
        let mut rows = left_tag_rows(tags).to_vec();
        rows.extend(right_tag_rows(tags));
        (rows, 168.0)
    } else {
        (summary_tag_rows(tags).to_vec(), 96.0)
    };
    div()
        .debug_selector(|| "tags-preview".into())
        .flex()
        .flex_col()
        .gap(px(8.0))
        .child(
            div()
                .flex()
                .flex_row()
                .flex_wrap()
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
                        .children(cancel_preview)
                        .child(action_button(
                            compact(button(
                                "preview-audio",
                                "Preview Audio",
                                Tone::Primary,
                                theme,
                            ))
                            .debug_selector(|| "preview-audio".into()),
                            can_preview,
                            cx.listener(|view, _, _, cx| view.dispatch(SessionIntent::Preview, cx)),
                        )),
                ),
        )
        .child(tag_table(rows, label_width, theme))
        .child(action_button(
            button(
                "show-all-tags",
                if show_all {
                    "Show Fewer Tags"
                } else {
                    "Show All Tags"
                },
                Tone::Secondary,
                theme,
            )
            .debug_selector(|| "show-all-tags".into())
            .w_full()
            .rounded(px(7.0)),
            true,
            cx.listener(|view, _, _, cx| {
                view.show_all_tags = !view.show_all_tags;
                cx.notify();
            }),
        ))
        .into_any_element()
}
