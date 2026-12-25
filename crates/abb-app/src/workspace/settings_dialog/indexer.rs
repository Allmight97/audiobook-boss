use abb_engine::remote_source::{
    ConnectionTest, IndexerDraftSnapshot, RemoteDraftStatus, RemoteUiIntent,
};
use gpui::{div, prelude::*, px, AnyElement, Context, FontWeight};

use super::{checkbox_option, AppSettingsModal};
use crate::theme::{color, Theme};
use crate::ui::info_tip::{info_tip, InfoTipSlots, TipEvent};
use crate::ui::{action_button, button, muted, said, section_header, Tone};

fn toggled_categories(selected: &[u32], id: u32) -> Vec<u32> {
    if selected.contains(&id) {
        selected
            .iter()
            .copied()
            .filter(|value| *value != id)
            .collect()
    } else {
        let mut next = selected.to_vec();
        next.push(id);
        next
    }
}

fn help_content(theme: &Theme) -> AnyElement {
    div()
        .flex()
        .flex_col()
        .gap(px(6.0))
        .child(
            div()
                .font_weight(FontWeight::SEMIBOLD)
                .text_sm()
                .child(said("Use HTTPS when available")),
        )
        .child(muted(
            "HTTPS encrypts your API key, searches, and results and verifies the server’s identity.",
            theme,
        ))
        .child(muted(
            "Enable HTTPS on Prowlarr or your reverse proxy using a certificate trusted by this \
             device. Enter its matching HTTPS address here, then choose Test.",
            theme,
        ))
        .child(muted(
            "HTTP remains available if you accept an unencrypted connection.",
            theme,
        ))
        .into_any_element()
}

fn security_notice(connection: &IndexerDraftSnapshot, theme: &Theme) -> AnyElement {
    if connection.uses_http {
        div()
            .debug_selector(|| "app-settings-indexer-http-warning".into())
            .text_sm()
            .text_color(color(theme.text_error))
            .child(said(
                "HTTP is unencrypted. Your API key, searches, and results could be read or \
                 modified by someone able to intercept this connection.",
            ))
            .into_any_element()
    } else {
        muted("HTTPS recommended.", theme).into_any_element()
    }
}

fn category_picker(
    connection: &IndexerDraftSnapshot,
    theme: &Theme,
    cx: &Context<AppSettingsModal>,
) -> AnyElement {
    let selected = connection.category_ids.clone();
    let rows = connection.category_options.iter().map(|option| {
        let id = option.id;
        let checked = selected.contains(&id);
        let current = selected.clone();
        let on_toggle = cx.listener(move |view, _: &bool, _, cx| {
            let next = toggled_categories(&current, id);
            view.dispatch_remote(
                RemoteUiIntent::EditConnection {
                    base_url: None,
                    category_ids: Some(next),
                    api_key: None,
                },
                cx,
            );
        });
        checkbox_option(
            ("app-settings-indexer-category", id as usize),
            format!("app-settings-indexer-category-{id}"),
            option.label.clone(),
            checked,
            theme,
            move |value, window, cx| on_toggle(&value, window, cx),
        )
    });
    let refusal = connection.empty_categories_refused.then(|| {
        let recommended = connection
            .category_options
            .iter()
            .find(|option| option.recommended)
            .map(|option| format!(" {} is recommended.", option.label))
            .unwrap_or_default();
        div()
            .debug_selector(|| "indexer-category-required".into())
            .text_sm()
            .text_color(color(theme.text_error))
            .child(said(format!("One category is required.{recommended}")))
    });
    div()
        .flex()
        .flex_col()
        .gap(px(4.0))
        .child(
            div()
                .flex()
                .flex_row()
                .flex_wrap()
                .gap(px(12.0))
                .children(rows),
        )
        .children(refusal)
        .into_any_element()
}

fn status_lines(connection: &IndexerDraftSnapshot, theme: &Theme) -> Vec<AnyElement> {
    let error = |message: &String| (message.clone(), theme.text_error);
    let save = match &connection.save {
        RemoteDraftStatus::Failed { error: failure } => Some(error(&failure.message)),
        RemoteDraftStatus::Idle | RemoteDraftStatus::Running | RemoteDraftStatus::Succeeded => None,
    };
    let test = match &connection.test {
        ConnectionTest::Idle | ConnectionTest::Running => None,
        ConnectionTest::Answered { ok: true, message } => {
            Some((message.clone(), theme.text_secondary))
        }
        ConnectionTest::Answered { ok: false, message } => Some(error(message)),
        ConnectionTest::Failed { error: failure } => Some(error(&failure.message)),
    };
    [
        (
            "app-settings-indexer-draft-error",
            connection
                .draft_error
                .as_ref()
                .map(|failure| error(&failure.message)),
        ),
        ("app-settings-indexer-save-error", save),
        ("app-settings-indexer-test-status", test),
    ]
    .into_iter()
    .filter_map(|(selector, line)| {
        let (message, text_color) = line?;
        Some(
            div()
                .debug_selector(move || selector.into())
                .text_sm()
                .text_color(color(text_color))
                .child(said(message))
                .into_any_element(),
        )
    })
    .collect()
}

fn field_row(label: &'static str, field: AnyElement, theme: &Theme) -> AnyElement {
    div()
        .flex()
        .flex_row()
        .items_center()
        .gap(px(8.0))
        .child(div().w(px(84.0)).child(muted(label, theme)))
        .child(div().flex_1().min_w(px(0.0)).child(field))
        .into_any_element()
}

pub(super) fn render(
    view: &AppSettingsModal,
    connection: &IndexerDraftSnapshot,
    theme: &Theme,
    cx: &Context<AppSettingsModal>,
) -> AnyElement {
    let saving = connection.save == RemoteDraftStatus::Running;
    let testing = connection.test == ConnectionTest::Running;
    let url_field = div()
        .debug_selector(|| "app-settings-indexer-url".into())
        .w_full()
        .child(view.indexer_url_field.render(theme))
        .into_any_element();
    let api_key_field = div()
        .debug_selector(|| "app-settings-indexer-api-key".into())
        .w_full()
        .child(view.indexer_api_key_field.render(theme))
        .into_any_element();
    let heading = div()
        .flex()
        .flex_row()
        .items_center()
        .gap(px(8.0))
        .child(section_header("Indexer connection"))
        .child(info_tip(
            InfoTipSlots {
                name: "About the indexer connection",
                trigger: "app-settings-indexer-help-toggle",
                card: "app-settings-indexer-help",
                width: 360.0,
                content: help_content(theme),
            },
            view.indexer_help,
            cx.listener(|view, event: &TipEvent, _, cx| {
                view.indexer_help = view.indexer_help.apply(*event);
                cx.notify();
            }),
            theme,
        ));
    let actions = div()
        .flex()
        .flex_row()
        .items_center()
        .gap(px(8.0))
        .child(action_button(
            button(
                "app-settings-indexer-save",
                if saving { "Saving…" } else { "Save" },
                Tone::Primary,
                theme,
            )
            .debug_selector(|| "app-settings-indexer-save".into()),
            !saving,
            cx.listener(|view, _, _, cx| {
                view.dispatch_remote(RemoteUiIntent::SaveConnection, cx);
            }),
        ))
        .child(action_button(
            button(
                "app-settings-indexer-test",
                if testing { "Testing…" } else { "Test" },
                Tone::Secondary,
                theme,
            )
            .debug_selector(|| "app-settings-indexer-test".into()),
            !testing,
            cx.listener(|view, _, _, cx| {
                view.dispatch_remote(RemoteUiIntent::TestConnection, cx);
            }),
        ));
    div()
        .flex()
        .flex_col()
        .gap(px(6.0))
        .child(heading)
        .child(muted(
            "Your API key is stored in your operating system’s credential store.",
            theme,
        ))
        .child(field_row("URL", url_field, theme))
        .child(security_notice(connection, theme))
        .child(field_row(
            "Categories",
            category_picker(connection, theme, cx),
            theme,
        ))
        .child(field_row("API key", api_key_field, theme))
        .children(connection.api_key_configured.then(|| {
            muted(
                "An API key is configured. Enter a new key only to replace it.",
                theme,
            )
            .debug_selector(|| "app-settings-indexer-key-configured".into())
        }))
        .child(actions)
        .children(status_lines(connection, theme))
        .into_any_element()
}
