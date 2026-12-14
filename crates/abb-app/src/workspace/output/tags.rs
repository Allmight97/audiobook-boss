use abb_engine::session::{OutputSnapshot, SessionIntent, TagPreview};
use gpui::{div, prelude::*, px, AnyElement, Context, SharedString};

use super::panel::OutputAndTagsPanel;
use crate::theme::{color, Theme};
use crate::ui::{
    action_button, bind_click, button, compact, muted, section_header, styled_button, Tone,
    LABEL_TEXT,
};

pub(super) fn all_tag_rows(tags: &TagPreview) -> [(&'static str, &str); 12] {
    [
        ("Title (Book Title)", tags.title.as_str()),
        ("Album (Book Title)", tags.album.as_str()),
        ("Artist (Author)", tags.artist.as_str()),
        ("Album Artist (Author)", tags.album_artist.as_str()),
        ("Composer (Narrator)", tags.composer.as_str()),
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

fn tag_table<const N: usize>(
    rows: [(&'static str, &str); N],
    label_width: f32,
    theme: &Theme,
) -> AnyElement {
    div()
        .debug_selector(|| "tag-table".into())
        .flex()
        .flex_col()
        .py(px(2.0))
        .rounded(px(6.0))
        .bg(color(theme.bg_input))
        .children(rows.into_iter().map(|(label, value)| {
            div()
                .flex()
                .flex_row()
                .items_center()
                .gap(px(8.0))
                .px(px(10.0))
                .py(px(1.0))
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
    let active = output
        .preview_run
        .as_ref()
        .filter(|run| !run.operation.state.is_finished());
    let can_preview = has_titles && !output.submission_in_progress && active.is_none();
    let cancel_preview = active.map(|run| {
        let run_id = run.operation.operation_id.as_str().to_string();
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
                view.dispatch(
                    SessionIntent::CancelPreview {
                        run_id: run_id.clone(),
                        child_job_id: None,
                    },
                    cx,
                );
            }),
        )
    });
    let show_all = view.show_all_tags;
    let table = if show_all {
        tag_table(all_tag_rows(tags), 168.0, theme)
    } else {
        tag_table(summary_tag_rows(tags), 96.0, theme)
    };
    div()
        .debug_selector(|| "tags-preview".into())
        .flex()
        .flex_col()
        .gap(px(6.0))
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
                        .child(bind_click(
                            compact(styled_button(
                                "preview-audio",
                                "Preview Audio",
                                Tone::Primary,
                                can_preview,
                                theme,
                            ))
                            .debug_selector(|| "preview-audio".into()),
                            can_preview,
                            cx.listener(|view, _, _, cx| view.dispatch(SessionIntent::Preview, cx)),
                        )),
                ),
        )
        .child(table)
        .child(action_button(
            compact(button(
                "show-all-tags",
                if show_all {
                    "Show Fewer Tags"
                } else {
                    "Show All Tags"
                },
                Tone::Secondary,
                theme,
            ))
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
