use abb_engine::audio::AudioFile;
use abb_engine::session::{CueChoice, CueStatus, RestartOffer, SessionIntent, TitleSnapshot};
use gpui::{div, prelude::*, px, AnyElement, Context, SharedString};

use super::drag::{DragGhost, DraggedSource};
use super::text::{audio_properties, basename, file_details};
use super::{Scene, WorkspaceView};
use crate::theme::{color, Theme};
use crate::ui::{action_button, button, icon_button, muted, said, Tone};

fn cue_label(choice: CueChoice) -> &'static str {
    match choice {
        CueChoice::ConfirmHundredths => "Use hundredths",
        CueChoice::Ignore => "Ignore CUE",
    }
}

fn cue_note(status: CueStatus) -> Option<&'static str> {
    match status {
        CueStatus::NeedsConfirmation => Some(
            "This CUE uses nonstandard timestamps. Interpret the final field as hundredths of a \
             second?",
        ),
        CueStatus::Ignored => Some("CUE ignored. Converting without its chapters."),
        CueStatus::Ready => Some("CUE chapters accepted."),
        CueStatus::Invalid | CueStatus::EmbeddedPreferred => None,
    }
}

fn cue(
    title: &TitleSnapshot,
    index: usize,
    locked: bool,
    theme: &Theme,
    cx: &Context<WorkspaceView>,
) -> Option<AnyElement> {
    let probed = title.anchor.probed()?;
    let cue = probed.cue_source.as_ref()?;
    let chapters = probed.chapter_plan.chapters.len();
    let source = match cue.status {
        CueStatus::EmbeddedPreferred => "embedded audio",
        CueStatus::Ready
        | CueStatus::NeedsConfirmation
        | CueStatus::Invalid
        | CueStatus::Ignored => cue.file_name.as_str(),
    };
    let shown = !matches!(cue.status, CueStatus::Ignored | CueStatus::Invalid);
    let summary = shown.then(|| {
        let plural = if chapters == 1 { "" } else { "s" };
        format!("{chapters} chapter{plural} from {source}")
    });
    let input_id = title.anchor.input_id.clone();
    let buttons = cue.actions.iter().enumerate().map(|(slot, choice)| {
        let (choice, input_id) = (*choice, input_id.clone());
        action_button(
            button(
                ("cue", index * 4 + slot),
                cue_label(choice),
                Tone::Secondary,
                theme,
            )
            .accessibility_label(format!("{} for {}", cue_label(choice), title.anchor.label))
            .debug_selector(move || format!("cue-{index}-{slot}")),
            !locked,
            cx.listener(move |view, _, _, cx| {
                let input_id = input_id.clone();
                view.dispatch(SessionIntent::ChooseCue { input_id, choice }, cx);
            }),
        )
    });
    Some(
        div()
            .debug_selector(|| "cue-notice".into())
            .flex()
            .flex_col()
            .gap(px(4.0))
            .children(summary.map(|text| muted(text, theme)))
            .children((!cue.message.is_empty()).then(|| muted(cue.message.clone(), theme)))
            .children(cue_note(cue.status).map(|text| muted(text, theme)))
            .child(div().flex().flex_row().gap(px(6.0)).children(buttons))
            .into_any_element(),
    )
}

fn restart(
    offer: &RestartOffer,
    label: &str,
    index: usize,
    theme: &Theme,
    cx: &Context<WorkspaceView>,
) -> AnyElement {
    let (title_id, revision) = (offer.title_id.clone(), offer.revision);
    let keep_id = title_id.clone();
    div()
        .debug_selector(|| "restart-offer".into())
        .flex()
        .flex_col()
        .gap(px(4.0))
        .child(muted(
            format!(
                "This Save moves the export from {} to {}.",
                offer.from, offer.to
            ),
            theme,
        ))
        .child(
            div()
                .flex()
                .flex_row()
                .gap(px(6.0))
                .child(action_button(
                    button(("restart-title", index), "Restart", Tone::Primary, theme)
                        .accessibility_label(format!("Restart {label}")),
                    true,
                    cx.listener(move |view, _, _, cx| {
                        let title_id = title_id.clone();
                        view.dispatch(SessionIntent::RestartTitle { title_id, revision }, cx);
                    }),
                ))
                .child(action_button(
                    button(
                        ("keep-location", index),
                        "Keep Location",
                        Tone::Secondary,
                        theme,
                    )
                    .accessibility_label(format!("Keep Location for {label}")),
                    true,
                    cx.listener(move |view, _, _, cx| {
                        let title_id = keep_id.clone();
                        view.dispatch(SessionIntent::KeepTitleLocation { title_id, revision }, cx);
                    }),
                )),
        )
        .into_any_element()
}

fn source_text(file: &AudioFile, theme: &Theme) -> gpui::Div {
    div()
        .flex_1()
        .min_w(px(0.0))
        .flex()
        .flex_col()
        .child(div().text_sm().child(said(basename(file))))
        .child(
            muted(
                format!("{} · {}", file_details(file), audio_properties(file)),
                theme,
            )
            .text_xs(),
        )
}

fn source_row(
    title_id: &str,
    position: usize,
    count: usize,
    file: &AudioFile,
    locked: bool,
    theme: &Theme,
    cx: &Context<WorkspaceView>,
) -> AnyElement {
    let mover = |to: usize| {
        let title_id = title_id.to_string();
        cx.listener(
            move |view: &mut WorkspaceView, _: &gpui::ClickEvent, _, cx| {
                let title_id = title_id.clone();
                view.dispatch(
                    SessionIntent::ReorderSources {
                        title_id,
                        from: position,
                        to,
                    },
                    cx,
                );
            },
        )
    };
    let label = basename(file);
    let focus_border = color(theme.border_focus);
    let drop_title_id = title_id.to_string();
    let mut row = div()
        .id(SharedString::from(format!(
            "title-source-{}",
            file.input_id
        )))
        .debug_selector(|| "title-source".into())
        .flex()
        .flex_row()
        .items_center()
        .gap(px(6.0))
        .rounded(px(4.0))
        .border_1()
        .border_color(gpui::transparent_black());
    if !locked {
        let payload = DraggedSource {
            title_id: title_id.to_string(),
            from: position,
            label: label.clone(),
        };
        row = row
            .on_drag(payload, |dragged, _, _, cx| {
                let text = dragged.label.clone();
                cx.new(|_| DragGhost::new(text))
            })
            .drag_over::<DraggedSource>(move |style, _, _, _| style.border_color(focus_border))
            .on_drop(cx.listener(move |view, dragged: &DraggedSource, _, cx| {
                if dragged.title_id == drop_title_id {
                    view.reorder_source(dragged.title_id.clone(), dragged.from, position, cx);
                }
            }));
    }
    let grip = div()
        .flex_none()
        .w(px(12.0))
        .text_xs()
        .text_color(color(theme.text_muted))
        .child("⋮⋮");
    let grip = if locked {
        grip.opacity(0.3)
    } else {
        grip.cursor_grab()
    };
    row.child(grip)
        .child(muted((position + 1).to_string(), theme))
        .child(source_text(file, theme))
        .child(action_button(
            icon_button(
                ("source-up", position),
                "↑",
                format!("Move file {} ({label}) up", position + 1),
                Tone::Ghost,
                theme,
            )
            .debug_selector(move || format!("source-up-{position}")),
            !locked && position > 0,
            mover(position.saturating_sub(1)),
        ))
        .child(action_button(
            icon_button(
                ("source-down", position),
                "↓",
                format!("Move file {} ({label}) down", position + 1),
                Tone::Ghost,
                theme,
            )
            .debug_selector(move || format!("source-down-{position}")),
            !locked && position + 1 < count,
            mover(position + 1),
        ))
        .into_any_element()
}

fn sources(
    view: &WorkspaceView,
    title: &TitleSnapshot,
    index: usize,
    locked: bool,
    theme: &Theme,
    cx: &Context<WorkspaceView>,
) -> Option<AnyElement> {
    let count = title.sources.len();
    if count < 2 {
        return None;
    }
    let title_id = title.anchor.input_id.clone();
    let expanded = view.expanded.contains(&title_id);
    let (toggle_id, ungroup_id) = (title_id.clone(), title_id.clone());
    let toggle = action_button(
        button(
            ("sources-toggle", index),
            format!("{} {count} files", if expanded { "⌄" } else { "›" }),
            Tone::Ghost,
            theme,
        )
        .accessibility_label(format!(
            "{} {count} files in {}",
            if expanded { "Hide" } else { "Show" },
            title.anchor.label
        ))
        .aria_expanded(expanded)
        .debug_selector(move || format!("sources-toggle-{index}")),
        true,
        cx.listener(move |view, _, _, cx| view.toggle_expanded(&toggle_id, cx)),
    );
    let list = expanded.then(|| {
        div()
            .flex()
            .flex_col()
            .gap(px(4.0))
            .pl(px(12.0))
            .border_l_1()
            .border_color(color(theme.border_secondary))
            .children(title.sources.iter().enumerate().map(|(position, source)| {
                source_row(&title_id, position, count, &source.file, locked, theme, cx)
            }))
            .child(action_button(
                button(
                    ("ungroup", index),
                    "Separate into individual titles",
                    Tone::Secondary,
                    theme,
                )
                .accessibility_label(format!(
                    "Separate into individual titles: {}",
                    title.anchor.label
                ))
                .debug_selector(|| "ungroup".into()),
                !locked,
                cx.listener(move |view, _, _, cx| {
                    let title_id = ungroup_id.clone();
                    view.dispatch(SessionIntent::Ungroup { title_id }, cx);
                }),
            ))
    });
    Some(
        div()
            .flex()
            .flex_col()
            .gap(px(4.0))
            .child(toggle)
            .children(list)
            .into_any_element(),
    )
}

pub fn render(
    view: &WorkspaceView,
    scene: &Scene,
    title: &TitleSnapshot,
    index: usize,
    theme: &Theme,
    cx: &Context<WorkspaceView>,
) -> Vec<AnyElement> {
    let locked = scene.titles.order_locked;
    let offers = scene
        .output
        .restart_offers
        .iter()
        .filter(|offer| offer.title_id == title.anchor.input_id)
        .map(|offer| restart(offer, &title.anchor.label, index, theme, cx));
    sources(view, title, index, locked, theme, cx)
        .into_iter()
        .chain(cue(title, index, locked, theme, cx))
        .chain(offers)
        .collect()
}
