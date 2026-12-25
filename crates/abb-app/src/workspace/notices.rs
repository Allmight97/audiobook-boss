use abb_engine::app_settings::{SettingsIntent, SettingsSnapshot, SettingsStatus};
use gpui::{div, prelude::*, px, AnyElement, Context};

use super::text::recovery_text;
use super::{Scene, WorkspaceView};
use crate::theme::{color, Theme};
use crate::ui::{action_button, button, compact, named_notice, panel, said, selectable_text, Tone};

#[cfg(target_os = "macos")]
const QUIT_AGAIN: &str = "Press ⌘Q again to quit";

#[cfg(not(target_os = "macos"))]
const QUIT_AGAIN: &str = "Press Ctrl+Q again to quit";

fn titled(id: &'static str, heading: &'static str, body: String, theme: &Theme) -> gpui::Div {
    div()
        .flex()
        .flex_col()
        .gap(px(2.0))
        .child(
            div()
                .font_weight(gpui::FontWeight::SEMIBOLD)
                .child(said(heading)),
        )
        .child(selectable_text(id, body, theme.text_primary))
}

pub fn settings_notice(
    view: &WorkspaceView,
    scene: &Scene,
    theme: &Theme,
    cx: &Context<WorkspaceView>,
) -> Option<AnyElement> {
    if view.settings_modal.read(cx).is_open() {
        return None;
    }
    persistence_notice(
        &scene.settings,
        theme,
        "settings-notice",
        cx.listener(|view, _, _, cx| view.dispatch_settings(SettingsIntent::Retry, cx)),
    )
}

pub(super) fn persistence_notice(
    settings: &SettingsSnapshot,
    theme: &Theme,
    id: &'static str,
    on_retry: impl Fn(&gpui::ClickEvent, &mut gpui::Window, &mut gpui::App) + 'static,
) -> Option<AnyElement> {
    let recovery = settings
        .recovery
        .as_ref()
        .map(recovery_text)
        .filter(|text| !text.is_empty());
    let keep_awake = settings.keep_awake_warning.clone();
    let notice = match &settings.status {
        SettingsStatus::Current => None,
        SettingsStatus::ReadFailed(error) => Some((
            "Using defaults",
            error.message.clone(),
            Some(("retry-settings-read", "Retry read")),
        )),
        SettingsStatus::SaveFailed(error) => Some((
            "Settings haven't been saved",
            format!(
                "Your current choices still apply for this session. {}",
                error.message
            ),
            Some(("retry-settings-save", "Retry save")),
        )),
        SettingsStatus::Recovered => Some((
            "Settings recovered",
            "ABB can read settings.toml again. Changes you make now are saved into it. Restart ABB to use your other saved settings.".into(),
            None,
        )),
    };
    if recovery.is_none() && keep_awake.is_none() && notice.is_none() {
        return None;
    }
    let retry = notice.map(|(heading, message, action)| {
        div()
            .flex()
            .flex_row()
            .items_end()
            .gap(px(12.0))
            .child(div().flex_1().min_w(px(0.)).child(titled(
                "settings-save-error-text",
                heading,
                message,
                theme,
            )))
            .children(action.map(|(key, label)| {
                action_button(
                    button(key, label, Tone::Primary, theme).debug_selector(move || key.into()),
                    true,
                    on_retry,
                )
            }))
    });
    Some(
        named_notice(panel(theme).id(id), id, "Settings notice")
            .debug_selector(move || id.into())
            .border_color(color(theme.border_focus))
            .children(
                recovery.map(|text| {
                    titled("settings-recovery-text", "Settings were reset", text, theme)
                }),
            )
            .children(keep_awake.map(|text| {
                titled(
                    "settings-keep-awake-text",
                    "Keep-awake unavailable",
                    text,
                    theme,
                )
            }))
            .children(retry)
            .into_any_element(),
    )
}

pub fn refusal(scene: &Scene, theme: &Theme, cx: &Context<WorkspaceView>) -> Option<AnyElement> {
    scene.notices.refusal.clone().map(|message| {
        named_notice(div().id("refusal-banner"), "refusal-banner", "Refused")
            .debug_selector(|| "refusal-banner".into())
            .flex()
            .flex_row()
            .justify_between()
            .items_center()
            .gap(px(12.0))
            .px(px(12.0))
            .py(px(8.0))
            .rounded(px(6.0))
            .border_1()
            .border_color(color(theme.border_primary))
            .bg(color(theme.bg_panel))
            .text_sm()
            .child(div().flex_1().child(selectable_text(
                "refusal-text",
                message,
                theme.text_primary,
            )))
            .child(action_button(
                compact(button("dismiss-refusal", "Dismiss", Tone::Secondary, theme))
                    .debug_selector(|| "dismiss-refusal".into()),
                true,
                cx.listener(|view, _, _, cx| view.link.dismiss_refusal(cx)),
            ))
            .into_any_element()
    })
}

pub fn quit_reminder(scene: &Scene, theme: &Theme) -> Option<AnyElement> {
    scene.notices.quit_reminder.then(|| {
        div()
            .absolute()
            .top(px(16.0))
            .left_0()
            .right_0()
            .flex()
            .justify_center()
            .child(
                named_notice(div().id("quit-reminder"), "quit-reminder", "Quit reminder")
                    .debug_selector(|| "quit-reminder".into())
                    .px(px(18.0))
                    .py(px(10.0))
                    .rounded(px(6.0))
                    .border_1()
                    .border_color(color(theme.border_primary))
                    .bg(color(theme.bg_panel))
                    .text_color(color(theme.text_primary))
                    .text_sm()
                    .shadow_md()
                    .child(said(QUIT_AGAIN)),
            )
            .into_any_element()
    })
}
