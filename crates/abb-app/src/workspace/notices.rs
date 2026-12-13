use abb_engine::app_settings::SettingsIntent;
use gpui::{div, prelude::*, px, AnyElement, Context};

use super::text::recovery_text;
use super::{Scene, WorkspaceView};
use crate::theme::{color, Theme};
use crate::ui::{action_button, button, panel, selectable_text, Tone};

pub const QUIT_AGAIN: &str = "Press Quit again to quit AudioBook Boss.";

fn titled(id: &'static str, heading: &'static str, body: String, theme: &Theme) -> gpui::Div {
    div()
        .flex()
        .flex_col()
        .gap(px(2.0))
        .child(div().font_weight(gpui::FontWeight::SEMIBOLD).child(heading))
        .child(selectable_text(id, body, theme.text_primary))
}

pub fn settings_notice(
    view: &WorkspaceView,
    scene: &Scene,
    theme: &Theme,
    cx: &Context<WorkspaceView>,
) -> Option<AnyElement> {
    if view.settings_open {
        return None;
    }
    let settings = &scene.settings;
    let recovery = settings
        .recovery
        .as_ref()
        .map(recovery_text)
        .filter(|text| !text.is_empty());
    let keep_awake = settings.keep_awake_warning.clone();
    let save_error = settings
        .save_error
        .as_ref()
        .map(|error| error.message.clone());
    if recovery.is_none() && keep_awake.is_none() && save_error.is_none() {
        return None;
    }
    let retry = save_error.map(|message| {
        div()
            .flex()
            .flex_row()
            .items_end()
            .gap(px(12.0))
            .child(div().flex_1().child(titled(
                "settings-save-error-text",
                "Settings haven't been saved",
                format!("Your current choices still apply for this session. {message}"),
                theme,
            )))
            .child(action_button(
                button("retry-settings-save", "Retry save", Tone::Primary, theme)
                    .debug_selector(|| "retry-settings-save".into()),
                true,
                cx.listener(|view, _, _, cx| view.dispatch_settings(SettingsIntent::Retry, cx)),
            ))
    });
    Some(
        panel(theme)
            .debug_selector(|| "settings-notice".into())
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
        panel(theme)
            .debug_selector(|| "refusal-banner".into())
            .flex_row()
            .justify_between()
            .items_center()
            .border_color(color(theme.text_error))
            .child(div().flex_1().child(selectable_text(
                "refusal-text",
                message,
                theme.text_primary,
            )))
            .child(action_button(
                button("dismiss-refusal", "Dismiss", Tone::Secondary, theme)
                    .debug_selector(|| "dismiss-refusal".into()),
                true,
                cx.listener(|view, _, _, cx| view.link.dismiss_refusal(cx)),
            ))
            .into_any_element()
    })
}

pub fn quit_reminder(scene: &Scene, theme: &Theme) -> Option<AnyElement> {
    scene.notices.quit_reminder.then(|| {
        panel(theme)
            .debug_selector(|| "quit-reminder".into())
            .border_color(color(theme.border_focus))
            .child(QUIT_AGAIN)
            .into_any_element()
    })
}
