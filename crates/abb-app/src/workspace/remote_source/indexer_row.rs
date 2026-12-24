use abb_engine::remote_source::{
    ReleaseGrabSnapshot, ReleaseGrabStatus, RemoteRelease, RemoteUiIntent,
};
use gpui::{div, prelude::*, px, AnyElement, ClickEvent, Context, FontWeight, Role, SharedString};

use super::format::{format_release_size_bytes, grab_button_label, release_protocol_label};
use super::RemoteSourceModal;
use crate::theme::{color, Theme};
use crate::ui::{action_button, button, chip, focusable, muted, said, Tone};

pub struct ReleaseRowState<'a> {
    pub index: usize,
    pub selected: bool,
    pub grab: Option<&'a ReleaseGrabSnapshot>,
    pub detail_error: Option<&'a str>,
    pub busy: bool,
}

pub fn render_release_row(
    release: &RemoteRelease,
    state: ReleaseRowState<'_>,
    theme: &Theme,
    cx: &Context<RemoteSourceModal>,
) -> AnyElement {
    let border = if state.selected {
        theme.border_focus
    } else {
        theme.border_primary
    };
    let bg = if state.selected {
        theme.bg_hover
    } else {
        theme.bg_panel
    };
    div()
        .id(SharedString::from(release.key.clone()))
        .flex()
        .flex_row()
        .items_start()
        .justify_between()
        .gap(px(10.0))
        .p(px(8.0))
        .rounded(px(6.0))
        .border_1()
        .border_color(color(border))
        .bg(color(bg))
        .child(release_main(
            state.index,
            state.selected,
            release,
            theme,
            cx,
        ))
        .child(release_actions(release, state, theme, cx))
        .into_any_element()
}

fn release_main(
    index: usize,
    selected: bool,
    release: &RemoteRelease,
    theme: &Theme,
    cx: &Context<RemoteSourceModal>,
) -> AnyElement {
    let select_key = release.key.clone();
    let indexer_label = release.indexer.trim();
    let size = format_release_size_bytes(release.size_bytes);
    let facts = match release.seeders {
        Some(seeders) => format!("{size} · {seeders} seeders"),
        None => size,
    };
    let category_chips: Vec<AnyElement> = release
        .categories
        .iter()
        .map(|category| chip(category.name.clone(), theme).into_any_element())
        .collect();
    let select = div()
        .id(("remote-release-select", index))
        .flex_1()
        .min_w(px(0.0))
        .flex()
        .flex_col()
        .gap(px(4.0))
        .cursor_pointer()
        .on_click(cx.listener(move |view, event: &ClickEvent, _, cx| {
            let modifiers = event.modifiers();
            let multi = modifiers.platform || modifiers.control;
            view.dispatch_remote(
                RemoteUiIntent::SelectRelease {
                    key: select_key.clone(),
                    multi,
                },
                cx,
            );
        }))
        .child(
            div()
                .text_sm()
                .font_weight(FontWeight::SEMIBOLD)
                .child(said(release.title.clone())),
        )
        .child(
            div()
                .flex()
                .flex_row()
                .flex_wrap()
                .items_center()
                .gap(px(6.0))
                .child(chip(release_protocol_label(&release.protocol), theme))
                .children(category_chips)
                .when(!indexer_label.is_empty(), |row| {
                    row.child(chip(indexer_label.to_string(), theme))
                })
                .child(muted(facts, theme)),
        );
    focusable(
        select.aria_selected(selected),
        Role::ListBoxOption,
        release.title.clone(),
        theme,
    )
}

fn release_actions(
    release: &RemoteRelease,
    state: ReleaseRowState<'_>,
    theme: &Theme,
    cx: &Context<RemoteSourceModal>,
) -> AnyElement {
    let ReleaseRowState {
        index,
        grab,
        detail_error,
        busy,
        ..
    } = state;
    let sent = matches!(grab.map(|item| &item.status), Some(ReleaseGrabStatus::Sent));
    let grab_key = release.key.clone();
    let grab_btn = action_button(
        button(
            ("remote-release-grab", index),
            grab_button_label(grab),
            Tone::Secondary,
            theme,
        )
        .accessibility_label(format!("{} {}", grab_button_label(grab), release.title)),
        !busy && !sent,
        cx.listener(move |view, _, _, cx| {
            view.dispatch_remote(
                RemoteUiIntent::GrabRelease {
                    key: grab_key.clone(),
                },
                cx,
            );
        }),
    );
    let details_btn = release.detail_url.clone().map(|url| {
        let key = release.key.clone();
        action_button(
            button(
                ("remote-release-details", index),
                "View details ↗",
                Tone::Ghost,
                theme,
            )
            .accessibility_label(format!("View details for {}", release.title)),
            true,
            cx.listener(move |view, _, _, cx| {
                view.open_detail_url(key.clone(), url.clone(), cx);
            }),
        )
    });
    let grab_error = grab
        .filter(|item| item.status == ReleaseGrabStatus::Error && !item.message.trim().is_empty())
        .map(|item| error_line(item.message.clone(), theme));
    let open_error = detail_error.map(|message| error_line(message.to_string(), theme));
    div()
        .flex_none()
        .flex()
        .flex_col()
        .items_end()
        .gap(px(4.0))
        .child(
            div()
                .flex()
                .flex_row()
                .items_center()
                .gap(px(6.0))
                .child(grab_btn)
                .children(details_btn),
        )
        .children(grab_error)
        .children(open_error)
        .into_any_element()
}

fn error_line(message: String, theme: &Theme) -> AnyElement {
    div()
        .text_xs()
        .text_color(color(theme.text_error))
        .child(said(message))
        .into_any_element()
}
