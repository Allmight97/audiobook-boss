use abb_engine::remote_source::{ProviderId, RemoteUiIntent, RemoteUiSnapshot};
use gpui::{deferred, div, prelude::*, px, rgba, AnyElement, Context, SharedString};
use gpui_base::FocusTrapElement;

use super::model::LaneControls;
use super::{RemoteSourceModal, PROVIDER_MENU};
use crate::theme::{color, Theme};
use crate::ui::dialog::{DismissDialog, DIALOG_CONTEXT};
use crate::ui::dropdown::Dropdown;
use crate::ui::{action_button, button, muted, section_header, Tone};

pub struct ModalContent {
    pub controls: LaneControls,
    pub status: String,
    pub lane_toolbar: Option<AnyElement>,
    pub lane_body: AnyElement,
}

pub fn render_modal(
    view: &RemoteSourceModal,
    remote: &RemoteUiSnapshot,
    content: ModalContent,
    theme: &Theme,
    cx: &Context<RemoteSourceModal>,
) -> AnyElement {
    let status = content.status;
    let card = div()
        .id(("remote-source-modal", 0usize))
        .key_context(DIALOG_CONTEXT)
        .track_focus(&view.focus)
        .on_action(cx.listener(|view, _: &DismissDialog, _, cx| view.close(cx)))
        .flex()
        .flex_col()
        .gap(px(12.0))
        .w(px(880.0))
        .max_w_full()
        .max_h(gpui::relative(0.88))
        .p(px(20.0))
        .rounded(px(10.0))
        .border_1()
        .border_color(color(theme.border_primary))
        .bg(color(theme.bg_panel))
        .text_color(color(theme.text_primary))
        .shadow_lg()
        .child(render_header(remote, content.controls, theme, cx))
        .child(
            div()
                .flex()
                .flex_row()
                .flex_wrap()
                .items_end()
                .gap(px(10.0))
                .child(render_provider_dropdown(view, remote, theme, cx))
                .children(content.lane_toolbar),
        )
        .when(!status.trim().is_empty(), |el| {
            el.child(
                div()
                    .debug_selector(|| "remote-source-status".into())
                    .px(px(10.0))
                    .py(px(6.0))
                    .rounded(px(6.0))
                    .bg(color(theme.bg_main))
                    .text_sm()
                    .text_color(color(theme.text_secondary))
                    .child(SharedString::from(status)),
            )
        })
        .child(
            div()
                .id(("remote-source-modal", 1usize))
                .flex()
                .flex_col()
                .gap(px(8.0))
                .overflow_y_scroll()
                .child(content.lane_body),
        )
        .focus_trap(("remote-source-modal", 2usize), &view.focus);
    deferred(
        div()
            .id(("remote-source-modal", 3usize))
            .debug_selector(|| "remote-source-modal".into())
            .absolute()
            .inset_0()
            .size_full()
            .flex()
            .items_center()
            .justify_center()
            .p(px(16.0))
            .bg(rgba(0x0000_0066))
            .occlude()
            .child(card),
    )
    .with_priority(0)
    .into_any_element()
}

fn render_header(
    remote: &RemoteUiSnapshot,
    controls: LaneControls,
    theme: &Theme,
    cx: &Context<RemoteSourceModal>,
) -> AnyElement {
    let logout = controls.logout.then(|| {
        action_button(
            button("remote-source-logout", "Logout", Tone::Secondary, theme)
                .debug_selector(|| "remote-source-logout".into()),
            !remote.busy,
            cx.listener(|view, _, _, cx| {
                view.dispatch_remote(RemoteUiIntent::Disconnect, cx);
            }),
        )
    });
    div()
        .flex()
        .flex_row()
        .items_center()
        .justify_between()
        .gap(px(8.0))
        .child(section_header("Acquire Audiobooks"))
        .child(
            div()
                .flex()
                .flex_row()
                .items_center()
                .gap(px(8.0))
                .children(logout)
                .child(action_button(
                    button("remote-source-close", "Close", Tone::Secondary, theme)
                        .debug_selector(|| "remote-source-close".into()),
                    true,
                    cx.listener(|view, _, _, cx| view.close(cx)),
                )),
        )
        .into_any_element()
}

fn render_provider_dropdown(
    view: &RemoteSourceModal,
    remote: &RemoteUiSnapshot,
    theme: &Theme,
    cx: &Context<RemoteSourceModal>,
) -> AnyElement {
    let providers: Vec<(ProviderId, SharedString)> = if remote.providers.is_empty() {
        vec![
            (ProviderId::Audible, SharedString::from("Audible")),
            (ProviderId::Indexer, SharedString::from("Indexer")),
        ]
    } else {
        remote
            .providers
            .iter()
            .map(|provider| {
                (
                    provider.provider_id,
                    SharedString::from(provider.label.clone()),
                )
            })
            .collect()
    };
    let selected = providers
        .iter()
        .position(|(provider_id, _)| *provider_id == remote.lane);
    let options: Vec<SharedString> = providers.iter().map(|(_, label)| label.clone()).collect();
    let ids: Vec<ProviderId> = providers.iter().map(|(id, _)| *id).collect();
    let on_toggle = view.menu_toggle(PROVIDER_MENU, cx);
    let on_choose = cx.listener(move |view, index: &usize, _, cx| {
        if let Some(&lane) = ids.get(*index) {
            view.select_lane(lane, cx);
        }
    });
    div()
        .flex()
        .flex_col()
        .gap(px(2.0))
        .child(muted("Source", theme))
        .child(
            Dropdown::new(PROVIDER_MENU, "Source", options, theme)
                .selected(selected)
                .open(view.is_menu_open(PROVIDER_MENU))
                .disabled(remote.busy)
                .on_toggle(move |open, window, cx| on_toggle(open, window, cx))
                .on_choose(move |index, window, cx| on_choose(&index, window, cx)),
        )
        .into_any_element()
}
