use std::path::Path;

use abb_engine::output_artifact::{
    ChoiceAvailability, CollisionPolicy, OutputCollisionKind, PlannedOutput, RenameRefusal,
};
use abb_engine::session::{CollisionReview, SessionIntent};
use gpui::{div, prelude::*, px, AnyElement, Context, SharedString};

use super::{Scene, WorkspaceView};
use crate::theme::{color, Theme};
use crate::ui::dialog::{dialog, DialogSlots};
use crate::ui::{action_button, button, inset, muted, said, selectable_text, Tone};

pub const TITLE: &str = "Resolve Existing File Conflicts";

pub fn body_text(count: usize) -> String {
    if count == 1 {
        "1 output conflict needs a decision before processing. How do you want to resolve it?"
            .to_string()
    } else {
        format!(
            "{count} output conflicts need a decision before processing. How do you want to \
             resolve them?"
        )
    }
}

fn collision_kind_label(kind: OutputCollisionKind) -> &'static str {
    match kind {
        OutputCollisionKind::ExistingFile => "Already exists in the output folder",
        OutputCollisionKind::BatchDuplicate => "Duplicate output path in this batch",
        OutputCollisionKind::SourceDestinationOverlap => "Matches a source audio file path",
        OutputCollisionKind::CanonicalPathOverlap => "Resolves to the same file on disk",
        OutputCollisionKind::CaseInsensitiveMatch => {
            "Matches a file name written with different case or accents"
        }
    }
}

fn refusal(choice: ChoiceAvailability, label: &str) -> Option<String> {
    match choice {
        ChoiceAvailability::Available => None,
        ChoiceAvailability::Refused { reason } => {
            let reason = match reason {
                RenameRefusal::TooLong => "a numbered name would be too long for a file name",
                RenameRefusal::Exhausted => "every numbered name from -1 to -99 is already taken",
            };
            Some(format!("{label} is unavailable: {reason}."))
        }
    }
}

fn output_row(output: &PlannedOutput, theme: &Theme) -> AnyElement {
    let path = output.resolved_path.as_str();
    let as_path = Path::new(path);
    let name = as_path
        .file_name()
        .map(|name| name.to_string_lossy().into_owned())
        .unwrap_or_else(|| path.to_string());
    let parent = as_path
        .parent()
        .map(|parent| parent.to_string_lossy().into_owned())
        .unwrap_or_default();
    let reason = output
        .collision
        .as_ref()
        .map(|info| collision_kind_label(info.kind));
    div()
        .id(SharedString::from(format!(
            "collision-{:?}-{}",
            output.kind, output.input_path
        )))
        .debug_selector(|| "collision-item".into())
        .flex()
        .flex_col()
        .p(px(8.0))
        .rounded(px(6.0))
        .border_1()
        .border_color(color(theme.border_primary))
        .child(
            div()
                .font_weight(gpui::FontWeight::SEMIBOLD)
                .child(said(name)),
        )
        .children(reason.map(|text| muted(text, theme)))
        .child(muted(parent, theme))
        .into_any_element()
}

fn footer(review: &CollisionReview, theme: &Theme, cx: &Context<WorkspaceView>) -> AnyElement {
    let review_id = review.review_id;
    let available = |choice| choice == ChoiceAvailability::Available;
    let policies = [
        (
            "collision-overwrite",
            "Overwrite Existing",
            Tone::Primary,
            available(review.choices.replace),
            CollisionPolicy::ReplaceExisting,
        ),
        (
            "collision-skip",
            "Skip Existing",
            Tone::Secondary,
            true,
            CollisionPolicy::SkipExisting,
        ),
        (
            "collision-rename",
            "Keep Existing",
            Tone::Secondary,
            available(review.choices.rename),
            CollisionPolicy::RenameNew,
        ),
    ]
    .map(|(id, label, tone, enabled, policy)| {
        action_button(
            button(id, label, tone, theme).debug_selector(move || id.into()),
            enabled,
            cx.listener(move |view, _, _, cx| {
                view.dispatch(
                    SessionIntent::ChooseCollisionPolicy { review_id, policy },
                    cx,
                );
            }),
        )
    });
    div()
        .flex()
        .flex_row()
        .gap(px(8.0))
        .children(policies)
        .child(action_button(
            button("collision-cancel", "Cancel", Tone::Ghost, theme)
                .debug_selector(|| "collision-cancel".into()),
            true,
            cx.listener(move |view, _, _, cx| {
                view.dispatch(SessionIntent::CancelCollisionReview { review_id }, cx);
            }),
        ))
        .into_any_element()
}

pub fn render(
    view: &WorkspaceView,
    scene: &Scene,
    theme: &Theme,
    cx: &Context<WorkspaceView>,
) -> Option<AnyElement> {
    let review = scene.output.collision_review.as_ref()?;
    let review_id = review.review_id;
    let refusals = [
        refusal(review.choices.replace, "Overwrite Existing"),
        refusal(review.choices.rename, "Keep Existing"),
    ];
    let body = div()
        .flex()
        .flex_col()
        .gap(px(8.0))
        .child(muted(body_text(review.outputs.len()), theme))
        .children(
            review
                .outputs
                .iter()
                .map(|output| output_row(output, theme)),
        )
        .children(
            refusals
                .into_iter()
                .flatten()
                .map(|text| muted(text, theme).into_any_element()),
        )
        .into_any_element();
    let dismiss = cx.listener(move |view, _: &(), _, cx| {
        view.dispatch(SessionIntent::CancelCollisionReview { review_id }, cx);
    });
    Some(
        dialog(
            "collision-dialog",
            &view.dialog_focus,
            DialogSlots {
                title: TITLE.into(),
                header_action: None,
                body,
                footer: Some(footer(review, theme, cx)),
                width: None,
            },
            theme,
            move |window, cx| dismiss(&(), window, cx),
        )
        .into_any_element(),
    )
}

fn restart_footer(
    title_id: &str,
    revision: u64,
    theme: &Theme,
    cx: &Context<WorkspaceView>,
) -> AnyElement {
    let restart_id = title_id.to_string();
    let keep_id = title_id.to_string();
    div()
        .flex()
        .flex_row()
        .gap(px(8.0))
        .child(action_button(
            button("restart-dialog-accept", "Restart", Tone::Primary, theme)
                .debug_selector(|| "restart-dialog-accept".into()),
            true,
            cx.listener(move |view, _, _, cx| {
                view.dispatch(
                    SessionIntent::RestartTitle {
                        title_id: restart_id.clone(),
                        revision,
                    },
                    cx,
                );
            }),
        ))
        .child(action_button(
            button(
                "restart-dialog-keep",
                "Keep Location",
                Tone::Secondary,
                theme,
            )
            .debug_selector(|| "restart-dialog-keep".into()),
            true,
            cx.listener(move |view, _, _, cx| {
                view.dispatch(
                    SessionIntent::KeepTitleLocation {
                        title_id: keep_id.clone(),
                        revision,
                    },
                    cx,
                );
            }),
        ))
        .into_any_element()
}

pub fn render_restart(
    view: &WorkspaceView,
    scene: &Scene,
    theme: &Theme,
    cx: &Context<WorkspaceView>,
) -> Option<AnyElement> {
    let offer = scene.output.restart_prompt.as_ref()?;
    let (title_id, revision) = (offer.title_id.clone(), offer.revision);
    let body = div()
        .flex()
        .flex_col()
        .gap(px(8.0))
        .child(muted("This Save changes where the audiobook goes.", theme))
        .child(
            inset(theme)
                .child(
                    div()
                        .flex()
                        .flex_row()
                        .gap(px(6.0))
                        .child(
                            div()
                                .font_weight(gpui::FontWeight::SEMIBOLD)
                                .child(said("From:")),
                        )
                        .child(selectable_text(
                            "restart-from-path",
                            offer.from.clone(),
                            theme.text_primary,
                        )),
                )
                .child(
                    div()
                        .flex()
                        .flex_row()
                        .gap(px(6.0))
                        .child(
                            div()
                                .font_weight(gpui::FontWeight::SEMIBOLD)
                                .child(said("To:")),
                        )
                        .child(selectable_text(
                            "restart-to-path",
                            offer.to.clone(),
                            theme.text_primary,
                        )),
                ),
        )
        .child(muted(
            "Restart it at the new location? Its unfinished output and any empty folders made for \
             it are removed. Keep Location lets the export finish where it is.",
            theme,
        ))
        .into_any_element();
    let footer = restart_footer(&title_id, revision, theme, cx);
    let dismiss = cx.listener(move |view, _: &(), _, cx| {
        view.dispatch(
            SessionIntent::KeepTitleLocation {
                title_id: title_id.clone(),
                revision,
            },
            cx,
        );
    });
    Some(
        dialog(
            "restart-dialog",
            &view.dialog_focus,
            DialogSlots {
                title: "Restart this export?".into(),
                header_action: None,
                body,
                footer: Some(footer),
                width: None,
            },
            theme,
            move |window, cx| dismiss(&(), window, cx),
        )
        .into_any_element(),
    )
}
