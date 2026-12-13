use abb_engine::session::{
    FieldAction, FormMode, MetadataField, MetadataSnapshot, MetadataStatus, SeriesPartWarning,
    SessionIntent, SubseriesPartWarning,
};
use gpui::{div, prelude::*, px, IntoElement};

use crate::theme::Theme;
use crate::ui::{action_button, button, muted, section_header, Tone};

use super::MetadataPanel;

pub(super) fn header_actions(
    metadata: &MetadataSnapshot,
    theme: &Theme,
    cx: &mut gpui::Context<MetadataPanel>,
) -> impl IntoElement {
    div()
        .flex()
        .flex_row()
        .flex_wrap()
        .gap(px(8.0))
        .child(action_button(
            button("metadata-lookup", "Find Metadata", Tone::Secondary, theme)
                .debug_selector(|| "metadata-lookup".into()),
            true,
            cx.listener(|panel, _, _, cx| panel.dispatch(SessionIntent::LookupOpen, cx)),
        ))
        .child(action_button(
            button("metadata-save", "Save All Changes", Tone::Primary, theme)
                .debug_selector(|| "metadata-save".into()),
            !metadata.save_in_progress,
            cx.listener(|panel, _, _, cx| panel.dispatch(SessionIntent::Save, cx)),
        ))
}

pub(super) fn render(
    panel: &MetadataPanel,
    metadata: &MetadataSnapshot,
    theme: &Theme,
    cx: &mut gpui::Context<MetadataPanel>,
) -> impl IntoElement {
    let count = metadata.form.selection_count;
    let mut content = div()
        .flex()
        .flex_col()
        .gap(px(8.0))
        .child(section_header("Metadata Form"));
    if metadata.form.mode == FormMode::Multi {
        content = content.child(
            muted(format!("{count} titles selected"), theme)
                .debug_selector(|| "metadata-multi-count".into()),
        );
    }
    if let Some(status) = &metadata.status {
        content = content.child(muted(status_text(status), theme));
    }
    if let Some(message) = &metadata.form.validation_message {
        content = content.child(muted(message.clone(), theme));
    }
    content = content.child(
        div()
            .flex()
            .flex_col()
            .gap(px(6.0))
            .child(row(
                panel,
                metadata,
                theme,
                cx,
                MetadataField::Title,
                MetadataField::Date,
            ))
            .child(row(
                panel,
                metadata,
                theme,
                cx,
                MetadataField::Author,
                MetadataField::Narrator,
            ))
            .child(row(
                panel,
                metadata,
                theme,
                cx,
                MetadataField::Series,
                MetadataField::SeriesPart,
            ))
            .child(row(
                panel,
                metadata,
                theme,
                cx,
                MetadataField::Subseries,
                MetadataField::SubseriesPart,
            ))
            .child(field(panel, metadata, theme, cx, MetadataField::Genre))
            .child(field(
                panel,
                metadata,
                theme,
                cx,
                MetadataField::Description,
            )),
    );
    if let Some(warning) = metadata.form.series_part_warning.as_ref() {
        content = content.child(muted(series_warning(warning), theme));
    }
    if let Some(warning) = metadata.form.subseries_part_warning.as_ref() {
        content = content.child(muted(subseries_warning(warning), theme));
    }
    content
}

fn row(
    panel: &MetadataPanel,
    metadata: &MetadataSnapshot,
    theme: &Theme,
    cx: &mut gpui::Context<MetadataPanel>,
    left: MetadataField,
    right: MetadataField,
) -> impl IntoElement {
    div()
        .flex()
        .flex_row()
        .gap(px(8.0))
        .child(field(panel, metadata, theme, cx, left))
        .child(field(panel, metadata, theme, cx, right))
}

fn field(
    panel: &MetadataPanel,
    metadata: &MetadataSnapshot,
    theme: &Theme,
    cx: &mut gpui::Context<MetadataPanel>,
    key: MetadataField,
) -> impl IntoElement {
    let Some(snapshot) = metadata.form.fields.iter().find(|field| field.field == key) else {
        return div().into_any_element();
    };
    let label = label(key);
    let value = if snapshot.mixed {
        "Multiple values".into()
    } else {
        String::new()
    };
    let input = if key == MetadataField::Description {
        Some(panel.description.render(theme))
    } else {
        panel
            .fields
            .iter()
            .find(|(field, _)| *field == key)
            .map(|(_, field)| field.render(theme))
    };
    let mut block = div()
        .flex_1()
        .min_w(px(0.0))
        .flex()
        .flex_col()
        .gap(px(3.0))
        .child(
            div()
                .flex()
                .flex_row()
                .justify_between()
                .child(muted(label, theme)),
        );
    if metadata.form.mode == FormMode::Multi {
        let binding = metadata.binding;
        let keep_link = panel.link.clone();
        let clear_link = panel.link.clone();
        let keep_tone = if snapshot.action == FieldAction::Keep {
            Tone::Primary
        } else {
            Tone::Secondary
        };
        let clear_tone = if snapshot.action == FieldAction::Blank {
            Tone::Primary
        } else {
            Tone::Secondary
        };
        block = block.child(
            div()
                .flex()
                .flex_row()
                .gap(px(3.0))
                .child(action_button(
                    button(format!("{key:?}-keep"), "Keep", keep_tone, theme),
                    true,
                    cx.listener(move |_, _, _, cx| {
                        keep_link
                            .dispatch_session(
                                SessionIntent::SetFieldAction {
                                    binding,
                                    field: key,
                                    action: FieldAction::Keep,
                                },
                                cx,
                            )
                            .detach();
                    }),
                ))
                .child(action_button(
                    button(format!("{key:?}-clear"), "Clear", clear_tone, theme),
                    true,
                    cx.listener(move |_, _, _, cx| {
                        clear_link
                            .dispatch_session(
                                SessionIntent::SetFieldAction {
                                    binding,
                                    field: key,
                                    action: FieldAction::Blank,
                                },
                                cx,
                            )
                            .detach();
                    }),
                )),
        );
    }
    block
        .children(input)
        .children(snapshot.mixed.then(|| muted(value, theme)))
        .into_any_element()
}

fn label(field: MetadataField) -> &'static str {
    match field {
        MetadataField::Title => "Book Title",
        MetadataField::Date => "Publication Date",
        MetadataField::Author => "Author",
        MetadataField::Narrator => "Narrator",
        MetadataField::Series => "Series",
        MetadataField::SeriesPart => "Book #",
        MetadataField::Subseries => "Sub-series",
        MetadataField::SubseriesPart => "Sub-series #",
        MetadataField::Genre => "Genre",
        MetadataField::Description => "Comments / Description",
    }
}
fn series_warning(warning: &SeriesPartWarning) -> String {
    match warning { SeriesPartWarning::Invalid { message } => message.clone(), SeriesPartWarning::MatchesSubseriesPart => "Book # matches sub-series #. Keep them aligned only when both series use the same sequence.".into(), SeriesPartWarning::MissingBookNumber => "Series detected - add Book # (series sequence) for ABS ordering.".into() }
}
fn subseries_warning(warning: &SubseriesPartWarning) -> String {
    match warning {
        SubseriesPartWarning::Invalid { message } => message.clone(),
        SubseriesPartWarning::MissingNumber => {
            "Sub-series detected - add sub-series # (series sequence) for ABS ordering.".into()
        }
    }
}
fn status_text(status: &MetadataStatus) -> String {
    match status {
        MetadataStatus::DraftInvalid { message } => message.clone(),
        MetadataStatus::SaveAlreadyInProgress => "Save already in progress...".into(),
        MetadataStatus::PreparingSave => "Preparing metadata save...".into(),
        MetadataStatus::SaveInvalid => "Fix metadata validation errors before saving.".into(),
        MetadataStatus::NoPendingChanges => "No pending metadata changes".into(),
        MetadataStatus::GroupedEditsKept => "Title edits saved in this session. Process the title to write them to its merged audiobook.".into(),
        MetadataStatus::SaveComplete { succeeded, failed, cancelled, waiting, held, outputs } => format!(
            "Metadata save complete: success={succeeded}, failed={failed}, cancelled={cancelled}{}{}{}",
            waiting_text(*waiting, "will be saved when the export reading it finishes."),
            waiting_text(*held, "from a download was not changed; the edit goes with its exports."),
            output_text(outputs),
        ),
        MetadataStatus::TagReadFailed { label, more } => {
            let suffix = if *more == 0 { String::new() } else { format!(" and {more} other {}", if *more == 1 { "file" } else { "files" }) };
            format!("Could not read the tags of {label}{suffix}. The fields shown are not its tags.")
        }
        MetadataStatus::SaveFailed { error } => error.message.clone(),
        MetadataStatus::DeferredWritesFinished { written, failed } => format!(
            "{}{}",
            waiting_text(*written, "saved after the export reading it finished."),
            waiting_text(*failed, "could not be saved after the export finished. Save again to retry titles still in the list."),
        ).trim().to_string(),
    }
}

fn waiting_text(count: usize, text: &str) -> String {
    if count == 0 {
        return String::new();
    }
    let files = if count == 1 {
        "1 file".to_string()
    } else {
        format!("{count} files")
    };
    format!(" {files} {text}")
}

fn output_text(outputs: &abb_engine::session::OutputEdits) -> String {
    let exports = |count: usize| {
        if count == 1 {
            "1 export".to_string()
        } else {
            format!("{count} exports")
        }
    };
    let mut text = String::new();
    if outputs.updated > 0 {
        text.push_str(&format!(" {} updated.", exports(outputs.updated)));
    }
    if outputs.elsewhere > 0 {
        text.push_str(&format!(
            " {} already finished keep their folder; their tags now name another.",
            exports(outputs.elsewhere)
        ));
    }
    if outputs.restart_offered > 0 {
        text.push_str(&format!(
            " {} would move; choose whether to restart.",
            exports(outputs.restart_offered)
        ));
    }
    if outputs.failed > 0 {
        text.push_str(&format!(
            " {} could not take the edit.",
            exports(outputs.failed)
        ));
    }
    text
}
