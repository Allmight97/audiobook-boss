use std::collections::HashSet;

use abb_engine::remote_source::{RemoteUiIntent, RemoteUiSnapshot};
use gpui::{div, prelude::*, px, AnyElement, Context, SharedString};

use super::format::multi_select_hint;
use super::indexer_row::{render_release_row, ReleaseRowState};
use super::model::{hidden_release_selection_count, visible_releases, ReleaseSort};
use super::{RemoteSourceModal, SORT_MENU};
use crate::theme::{color, Theme};
use crate::ui::dropdown::Dropdown;
use crate::ui::scroll::scroll_y;
use crate::ui::{action_button, button, muted, Tone};

pub fn toolbar(
    view: &RemoteSourceModal,
    remote: &RemoteUiSnapshot,
    connected: bool,
    theme: &Theme,
    cx: &Context<RemoteSourceModal>,
) -> Option<AnyElement> {
    if !connected {
        return None;
    }
    let sort_options: Vec<SharedString> = ReleaseSort::ALL
        .into_iter()
        .map(|sort| SharedString::from(sort.label()))
        .collect();
    let on_choose_sort = cx.listener(|view, index: &usize, _, cx| {
        if let Some(sort) = ReleaseSort::ALL.get(*index).copied() {
            view.release_sort = sort;
            cx.notify();
        }
    });
    let grab_label = if remote.indexer.selected_release_keys.len() > 1 {
        "Grab All"
    } else {
        "Grab"
    };
    Some(
        div()
            .flex()
            .flex_row()
            .flex_wrap()
            .items_end()
            .gap(px(8.0))
            .flex_1()
            .child(field_box(
                "Author",
                view.indexer_author_field.render(theme),
                140.0,
                theme,
            ))
            .child(field_box(
                "Title",
                view.indexer_title_field.render(theme),
                160.0,
                theme,
            ))
            .child(action_button(
                button("remote-indexer-search", "Search", Tone::Primary, theme)
                    .debug_selector(|| "remote-indexer-search".into()),
                !remote.busy,
                cx.listener(|view, _, _, cx| view.search_releases(cx)),
            ))
            .child(field_box(
                "Filter",
                view.release_filter_field.render(theme),
                150.0,
                theme,
            ))
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap(px(2.0))
                    .child(muted("Sort by", theme))
                    .child(
                        Dropdown::new(SORT_MENU, "Sort by", sort_options, theme)
                            .selected(
                                ReleaseSort::ALL
                                    .iter()
                                    .position(|sort| *sort == view.release_sort),
                            )
                            .open(view.is_menu_open(SORT_MENU))
                            .on_toggle(view.menu_toggle(SORT_MENU, cx))
                            .on_choose(move |index, window, cx| {
                                on_choose_sort(&index, window, cx);
                            }),
                    ),
            )
            .child(action_button(
                button("remote-indexer-grab", grab_label, Tone::Secondary, theme)
                    .debug_selector(|| "remote-indexer-grab".into()),
                !remote.busy && remote.indexer.can_grab_selection,
                cx.listener(|view, _, _, cx| {
                    view.dispatch_remote(RemoteUiIntent::GrabSelected, cx);
                }),
            ))
            .into_any_element(),
    )
}

fn field_box(label: &'static str, field: AnyElement, min_width: f32, theme: &Theme) -> AnyElement {
    div()
        .flex_1()
        .min_w(px(min_width))
        .flex()
        .flex_col()
        .gap(px(2.0))
        .child(muted(label, theme))
        .child(field)
        .into_any_element()
}

pub fn body(
    view: &RemoteSourceModal,
    remote: &RemoteUiSnapshot,
    connected: bool,
    theme: &Theme,
    cx: &Context<RemoteSourceModal>,
) -> AnyElement {
    if !connected {
        return setup_hint(remote, theme, cx);
    }
    let query = view.release_filter_field.value(cx);
    let visible = visible_releases(&remote.indexer.releases, query.as_ref(), view.release_sort);
    let selected: HashSet<&str> = remote
        .indexer
        .selected_release_keys
        .iter()
        .map(String::as_str)
        .collect();
    let summary = (!remote.indexer.releases.is_empty()).then(|| {
        let count = remote.indexer.selected_release_keys.len();
        let hidden =
            hidden_release_selection_count(&remote.indexer.selected_release_keys, &visible);
        let text = if hidden > 0 {
            format!(
                "{count} selected ({hidden} hidden by filter) · {}",
                multi_select_hint()
            )
        } else {
            format!("{count} selected · {}", multi_select_hint())
        };
        muted(text, theme)
    });
    let rows: Vec<AnyElement> = visible
        .iter()
        .enumerate()
        .map(|(index, release)| {
            let state = ReleaseRowState {
                index,
                selected: selected.contains(release.key.as_str()),
                grab: remote.indexer.release_grabs.get(&release.key),
                detail_error: view.detail_errors.get(&release.key).map(String::as_str),
                busy: remote.busy,
            };
            render_release_row(release, state, theme, cx)
        })
        .collect();
    div()
        .flex()
        .flex_col()
        .gap(px(8.0))
        .children(summary)
        .child(scroll_y(
            "remote-release-list",
            div()
                .debug_selector(|| "remote-release-list".into())
                .flex()
                .flex_col()
                .gap(px(6.0))
                .max_h(px(360.0))
                .children(rows),
            theme,
        ))
        .into_any_element()
}

fn setup_hint(
    remote: &RemoteUiSnapshot,
    theme: &Theme,
    cx: &Context<RemoteSourceModal>,
) -> AnyElement {
    let message = remote
        .account
        .as_ref()
        .and_then(|account| account.message.as_deref())
        .filter(|text| !text.trim().is_empty())
        .unwrap_or("Configure Indexer in Settings before searching.");
    div()
        .debug_selector(|| "remote-indexer-settings-needed".into())
        .flex()
        .flex_col()
        .items_start()
        .gap(px(10.0))
        .p(px(12.0))
        .rounded(px(6.0))
        .border_1()
        .border_color(color(theme.border_primary))
        .bg(color(theme.bg_main))
        .child(muted(message.to_string(), theme))
        .child(action_button(
            button(
                "remote-open-settings",
                "Open Settings",
                Tone::Primary,
                theme,
            )
            .debug_selector(|| "remote-open-settings".into()),
            true,
            cx.listener(|view, _, window, cx| view.open_settings(window, cx)),
        ))
        .into_any_element()
}
