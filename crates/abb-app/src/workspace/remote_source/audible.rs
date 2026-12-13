use std::collections::HashSet;
use std::ops::Range;
use std::rc::Rc;

use abb_engine::remote_source::{
    RemoteAcquisitionSnapshot, RemoteTitle, RemoteUiIntent, RemoteUiSnapshot,
};
use gpui::{div, prelude::*, px, uniform_list, AnyElement, Context};

use super::audible_progress::render_progress_card;
use super::audible_row::{render_title_row, TitleRowState, TITLE_LIST_MAX_HEIGHT, TITLE_ROW_PITCH};
use super::model::{selected_title_summary, visible_title_indices, LaneControls, TitleFilter};
use super::RemoteSourceModal;
use crate::theme::Theme;
use crate::ui::{action_button, button, checkbox_row, muted, Tone};

pub fn toolbar(
    view: &RemoteSourceModal,
    remote: &RemoteUiSnapshot,
    controls: LaneControls,
    theme: &Theme,
    cx: &Context<RemoteSourceModal>,
) -> AnyElement {
    if controls.library {
        signed_in_toolbar(view, remote, theme, cx)
    } else {
        signed_out_toolbar(view, remote, theme, cx)
    }
}

fn signed_out_toolbar(
    view: &RemoteSourceModal,
    remote: &RemoteUiSnapshot,
    theme: &Theme,
    cx: &Context<RemoteSourceModal>,
) -> AnyElement {
    let enabled = !remote.busy;
    div()
        .flex()
        .flex_row()
        .flex_wrap()
        .items_end()
        .gap(px(8.0))
        .flex_1()
        .child(action_button(
            button(
                "remote-audible-connect",
                "Connect Audible",
                Tone::Primary,
                theme,
            )
            .debug_selector(|| "remote-audible-connect".into()),
            enabled,
            cx.listener(|view, _, _, cx| view.start_audible_auth(cx)),
        ))
        .child(
            div()
                .flex_1()
                .min_w(px(220.0))
                .flex()
                .flex_col()
                .gap(px(2.0))
                .child(muted("Auth Handoff", theme))
                .child(view.handoff_field.render(theme)),
        )
        .child(action_button(
            button(
                "remote-audible-complete-auth",
                "Complete Auth",
                Tone::Secondary,
                theme,
            )
            .debug_selector(|| "remote-audible-complete-auth".into()),
            enabled,
            cx.listener(|view, _, _, cx| view.complete_audible_auth(cx)),
        ))
        .into_any_element()
}

fn signed_in_toolbar(
    view: &RemoteSourceModal,
    remote: &RemoteUiSnapshot,
    theme: &Theme,
    cx: &Context<RemoteSourceModal>,
) -> AnyElement {
    let can_acquire = !remote.busy && !remote.selected_title_ids.is_empty();
    let pdf_only = view.show_supplemental_pdf_only;
    let hide_unavailable = view.hide_unavailable_titles;
    let on_pdf_only = cx.listener(|view, checked: &bool, _, cx| {
        view.show_supplemental_pdf_only = *checked;
        cx.notify();
    });
    let on_hide_unavailable = cx.listener(|view, checked: &bool, _, cx| {
        view.hide_unavailable_titles = *checked;
        cx.notify();
    });
    div()
        .flex()
        .flex_row()
        .flex_wrap()
        .items_end()
        .gap(px(8.0))
        .flex_1()
        .child(action_button(
            button(
                "remote-audible-refresh",
                "Refresh Library",
                Tone::Secondary,
                theme,
            )
            .debug_selector(|| "remote-audible-refresh".into()),
            !remote.busy,
            cx.listener(|view, _, _, cx| {
                view.dispatch_remote(RemoteUiIntent::RefreshLibrary, cx);
            }),
        ))
        .child(action_button(
            button(
                "remote-audible-acquire",
                "Acquire Selected",
                Tone::Primary,
                theme,
            )
            .debug_selector(|| "remote-audible-acquire".into()),
            can_acquire,
            cx.listener(|view, _, _, cx| {
                view.dispatch_remote(RemoteUiIntent::AcquireSelected, cx);
            }),
        ))
        .child(
            div()
                .flex_1()
                .min_w(px(180.0))
                .flex()
                .flex_col()
                .gap(px(2.0))
                .child(muted("Filter", theme))
                .child(view.title_filter_field.render(theme)),
        )
        .child(checkbox_row(
            "remote-filter-pdf-only",
            "Supplemental PDF only",
            pdf_only,
            theme,
            move |checked, window, cx| on_pdf_only(&checked, window, cx),
        ))
        .child(checkbox_row(
            "remote-filter-hide-unavailable",
            "Hide unavailable",
            hide_unavailable,
            theme,
            move |checked, window, cx| on_hide_unavailable(&checked, window, cx),
        ))
        .into_any_element()
}

pub fn body(
    view: &RemoteSourceModal,
    remote: &RemoteUiSnapshot,
    acquisition: &RemoteAcquisitionSnapshot,
    controls: LaneControls,
    theme: &Theme,
    cx: &mut Context<RemoteSourceModal>,
) -> AnyElement {
    let query = view.title_filter_field.value(cx);
    let (summary, progress_card, rows) = {
        let library = &view.link.parts.remote_library.read(cx).value;
        let visible_indices = visible_title_indices(
            &library.titles,
            TitleFilter {
                query: query.as_ref(),
                supplemental_pdf_only: view.show_supplemental_pdf_only,
                hide_unavailable: view.hide_unavailable_titles,
            },
        );
        let visible: Vec<&RemoteTitle> = visible_indices
            .iter()
            .map(|&index| &library.titles[index])
            .collect();
        let summary = controls
            .library
            .then(|| selection_summary(remote, &visible, theme, cx));
        let progress_card = acquisition
            .job
            .as_deref()
            .map(|job| render_progress_card(job, library, theme, cx));
        let selected: HashSet<&str> = remote
            .selected_title_ids
            .iter()
            .map(String::as_str)
            .collect();
        let rows: Vec<(usize, TitleRowState)> = visible_indices
            .iter()
            .enumerate()
            .map(|(index, &source_index)| {
                let title = &library.titles[source_index];
                let state = TitleRowState {
                    index,
                    selected: selected.contains(title.title_id.as_str()),
                    include_pdf: remote
                        .include_pdf_by_title_id
                        .get(&title.title_id)
                        .copied()
                        .unwrap_or(false),
                    busy: remote.busy,
                };
                (source_index, state)
            })
            .collect();
        (summary, progress_card, rows)
    };
    let mut container = div().flex().flex_col().gap(px(8.0));
    if let Some(summary) = summary {
        container = container.child(summary);
    }
    if let Some(card) = progress_card {
        container = container.child(card);
    }
    if controls.library {
        container = container.child(title_list(rows, theme, cx));
    }
    container.into_any_element()
}

fn title_list(
    rows: Vec<(usize, TitleRowState)>,
    theme: &Theme,
    cx: &mut Context<RemoteSourceModal>,
) -> AnyElement {
    let rows = Rc::new(rows);
    let count = rows.len();
    let theme = *theme;
    let height = (count as f32 * TITLE_ROW_PITCH).clamp(TITLE_ROW_PITCH, TITLE_LIST_MAX_HEIGHT);
    uniform_list(
        "remote-title-list",
        count,
        cx.processor(move |view, range: Range<usize>, _, cx| {
            let visible_rows: Vec<(RemoteTitle, TitleRowState)> = {
                let library = &view.link.parts.remote_library.read(cx).value;
                range
                    .filter_map(|index| rows.get(index))
                    .filter_map(|&(source_index, state)| {
                        library
                            .titles
                            .get(source_index)
                            .map(|title| (title.clone(), state))
                    })
                    .collect()
            };
            visible_rows
                .iter()
                .map(|(title, state)| render_title_row(view, title, *state, &theme, cx))
                .collect::<Vec<_>>()
        }),
    )
    .debug_selector(|| "remote-title-list".into())
    .h(px(height))
    .into_any_element()
}

fn selection_summary(
    remote: &RemoteUiSnapshot,
    visible: &[&RemoteTitle],
    theme: &Theme,
    cx: &Context<RemoteSourceModal>,
) -> AnyElement {
    let summary = selected_title_summary(&remote.selected_title_ids, visible);
    let clear = (!remote.selected_title_ids.is_empty()).then(|| {
        action_button(
            button(
                "remote-clear-selection",
                "Clear selection",
                Tone::Ghost,
                theme,
            ),
            !remote.busy,
            cx.listener(|view, _, _, cx| {
                view.dispatch_remote(RemoteUiIntent::ClearTitles, cx);
            }),
        )
    });
    div()
        .flex()
        .flex_row()
        .items_center()
        .justify_between()
        .gap(px(8.0))
        .child(muted(summary, theme))
        .children(clear)
        .into_any_element()
}
