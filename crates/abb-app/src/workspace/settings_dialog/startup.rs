use abb_engine::app_settings::{PinnedDefaults, SettingsIntent, SettingsSnapshot, StartupBehavior};
use gpui::{div, prelude::*, px, AnyElement, Context, FontWeight, SharedString};

use super::labels::{format_concurrency, format_encoder_defaults, format_output_defaults};
use super::{radio_option, section, AppSettingsModal};
use crate::theme::Theme;
use crate::ui::{action_button, button, muted, Tone};

fn summary_row(label: &'static str, value: String, theme: &Theme) -> AnyElement {
    div()
        .flex()
        .flex_row()
        .gap(px(8.0))
        .text_sm()
        .child(
            div()
                .w(px(140.0))
                .font_weight(FontWeight::MEDIUM)
                .child(label),
        )
        .child(div().flex_1().child(muted(value, theme)))
        .into_any_element()
}

fn pinned_summary(pinned: Option<&PinnedDefaults>, theme: &Theme) -> AnyElement {
    let container = div()
        .debug_selector(|| "app-settings-summary".into())
        .flex()
        .flex_col()
        .gap(px(4.0));
    match pinned {
        None => container
            .child(
                div()
                    .debug_selector(|| "app-settings-no-pin".into())
                    .child(summary_row(
                        "Pinned defaults",
                        "Not pinned yet".into(),
                        theme,
                    )),
            )
            .into_any_element(),
        Some(pinned) => container
            .child(summary_row(
                "Pinned max jobs",
                format_concurrency(pinned.max_concurrent_jobs),
                theme,
            ))
            .child(summary_row(
                "Pinned encoder",
                format_encoder_defaults(&pinned.encoder_defaults),
                theme,
            ))
            .child(summary_row(
                "Pinned output folder",
                format_output_defaults(&pinned.output_defaults),
                theme,
            ))
            .into_any_element(),
    }
}

pub(super) fn startup(
    settings: &SettingsSnapshot,
    theme: &Theme,
    cx: &Context<AppSettingsModal>,
) -> AnyElement {
    let pinned = settings.settings.pinned_defaults.as_ref();
    let behavior = settings.settings.startup_behavior;
    let choose_last = cx.listener(|view, _: &(), _, cx| {
        view.dispatch_settings(
            SettingsIntent::SetStartupBehavior {
                behavior: StartupBehavior::RememberLastState,
            },
            cx,
        );
    });
    let choose_pinned = cx.listener(|view, _: &(), _, cx| {
        view.dispatch_settings(
            SettingsIntent::SetStartupBehavior {
                behavior: StartupBehavior::PinnedDefaults,
            },
            cx,
        );
    });
    let pinned_label: SharedString = if pinned.is_some() {
        "Use my pinned defaults".into()
    } else {
        "Use my pinned defaults (pin defaults first)".into()
    };
    section("Startup settings")
        .child(muted(
            "The encoder, output, and job controls save as you change them. \
             This chooses what the app restores on launch.",
            theme,
        ))
        .child(
            div()
                .flex()
                .flex_col()
                .gap(px(4.0))
                .child(radio_option(
                    "app-settings-startup-last",
                    "app-settings-startup-last",
                    "Remember my last settings",
                    behavior == StartupBehavior::RememberLastState,
                    false,
                    theme,
                    move |window, cx| choose_last(&(), window, cx),
                ))
                .child(radio_option(
                    "app-settings-startup-pinned",
                    "app-settings-startup-pinned",
                    pinned_label,
                    behavior == StartupBehavior::PinnedDefaults,
                    pinned.is_none(),
                    theme,
                    move |window, cx| choose_pinned(&(), window, cx),
                )),
        )
        .child(
            div().flex().flex_row().child(action_button(
                button(
                    "app-settings-pin-defaults",
                    "Use current settings as defaults",
                    Tone::Secondary,
                    theme,
                )
                .debug_selector(|| "app-settings-pin-defaults".into()),
                true,
                cx.listener(|view, _, _, cx| {
                    view.dispatch_settings(SettingsIntent::PinCurrentDefaults, cx);
                }),
            )),
        )
        .child(pinned_summary(pinned, theme))
        .into_any_element()
}

pub(super) fn reset(
    view: &AppSettingsModal,
    theme: &Theme,
    cx: &Context<AppSettingsModal>,
) -> AnyElement {
    let row = if view.reset_confirming {
        div()
            .flex()
            .flex_row()
            .items_center()
            .gap(px(8.0))
            .child(
                muted("Reset all settings?", theme)
                    .debug_selector(|| "app-settings-reset-confirm-prompt".into()),
            )
            .child(action_button(
                button("app-settings-reset-confirm", "Reset", Tone::Danger, theme)
                    .debug_selector(|| "app-settings-reset-confirm".into()),
                true,
                cx.listener(|view, _, _, cx| view.confirm_reset(cx)),
            ))
            .child(action_button(
                button(
                    "app-settings-reset-cancel",
                    "Cancel",
                    Tone::Secondary,
                    theme,
                )
                .debug_selector(|| "app-settings-reset-cancel".into()),
                true,
                cx.listener(|view, _, _, cx| view.cancel_reset_confirm(cx)),
            ))
    } else {
        div().flex().flex_row().child(action_button(
            button(
                "app-settings-reset",
                "Reset all settings to defaults",
                Tone::Secondary,
                theme,
            )
            .debug_selector(|| "app-settings-reset".into()),
            true,
            cx.listener(|view, _, _, cx| view.request_reset_confirm(cx)),
        ))
    };
    section("Reset").child(row).into_any_element()
}
