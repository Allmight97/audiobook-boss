use std::path::Path;

use abb_engine::output_artifact::{
    ChoiceAvailability, CollisionPolicy, OutputCollisionKind, PlannedOutput, RenameRefusal,
};
use abb_engine::session::{CollisionReview, SessionIntent};
use gpui::{div, prelude::*, px, AnyElement, Context, SharedString};

use super::{Scene, WorkspaceView};
use crate::theme::{color, Theme};
use crate::ui::dialog::{dialog, DialogSlots};
use crate::ui::{action_button, button, muted, Tone};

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
        OutputCollisionKind::CaseInsensitiveMatch => "Matches an existing file with different case",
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
                .child(SharedString::from(name)),
        )
        .children(reason.map(|text| muted(text, theme)))
        .child(muted(parent, theme))
        .into_any_element()
}

fn choose(
    view: &mut WorkspaceView,
    review_id: u64,
    policy: CollisionPolicy,
    cx: &mut Context<WorkspaceView>,
) {
    view.dispatch(
        SessionIntent::ChooseCollisionPolicy { review_id, policy },
        cx,
    );
}

fn footer(review: &CollisionReview, theme: &Theme, cx: &Context<WorkspaceView>) -> AnyElement {
    let review_id = review.review_id;
    let replace_ok = review.choices.replace == ChoiceAvailability::Available;
    let rename_ok = review.choices.rename == ChoiceAvailability::Available;
    div()
        .flex()
        .flex_row()
        .gap(px(8.0))
        .child(action_button(
            button(
                "collision-overwrite",
                "Overwrite Existing",
                Tone::Primary,
                theme,
            )
            .debug_selector(|| "collision-overwrite".into()),
            replace_ok,
            cx.listener(move |view, _, _, cx| {
                choose(view, review_id, CollisionPolicy::ReplaceExisting, cx);
            }),
        ))
        .child(action_button(
            button("collision-skip", "Skip Existing", Tone::Secondary, theme)
                .debug_selector(|| "collision-skip".into()),
            true,
            cx.listener(move |view, _, _, cx| {
                choose(view, review_id, CollisionPolicy::SkipExisting, cx);
            }),
        ))
        .child(action_button(
            button("collision-rename", "Keep Existing", Tone::Secondary, theme)
                .debug_selector(|| "collision-rename".into()),
            rename_ok,
            cx.listener(move |view, _, _, cx| {
                choose(view, review_id, CollisionPolicy::RenameNew, cx);
            }),
        ))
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
                body,
                footer: footer(review, theme, cx),
            },
            theme,
            move |window, cx| dismiss(&(), window, cx),
        )
        .into_any_element(),
    )
}
