use abb_engine::session::SessionIntent;
use gpui::{div, prelude::*, px, AnyElement, Context, SharedString};

use super::audio::editor;
use super::{Scene, WorkspaceView};
use crate::theme::Theme;
use crate::ui::{action_button, button, muted, panel, Tone};

pub fn selection_trigger(
    view: &WorkspaceView,
    scene: &Scene,
    theme: &Theme,
    cx: &Context<WorkspaceView>,
) -> Option<AnyElement> {
    let count = scene.selection.selected_indices.len();
    if count < 2 {
        return None;
    }
    let trigger = action_button(
        button(
            "selection-audio",
            format!("Audio settings · {count} titles"),
            Tone::Secondary,
            theme,
        )
        .debug_selector(|| "selection-audio".into()),
        !scene.titles.order_locked,
        cx.listener(|view, _, _, cx| view.toggle_selection_audio(cx)),
    );
    let open = view.selection_audio_open && !scene.titles.order_locked;
    let popover = open
        .then(|| selection_panel(view, scene, count, theme, cx))
        .flatten();
    Some(
        div()
            .flex()
            .flex_col()
            .child(trigger)
            .children(popover)
            .into_any_element(),
    )
}

fn selection_panel(
    view: &WorkspaceView,
    scene: &Scene,
    count: usize,
    theme: &Theme,
    cx: &Context<WorkspaceView>,
) -> Option<AnyElement> {
    let selection = scene.audio.selection.as_ref()?;
    let ids = scene.selected_ids();
    Some(
        gpui::deferred(
            gpui::anchored().child(
                panel(theme)
                    .debug_selector(|| "selection-audio-panel".into())
                    .occlude()
                    .w(px(420.0))
                    .shadow_md()
                    .child(
                        div()
                            .font_weight(gpui::FontWeight::SEMIBOLD)
                            .child(SharedString::from(format!(
                                "Audio for {count} selected titles"
                            ))),
                    )
                    .child(muted(
                        "Changes apply to these titles. Other settings stay as they are.",
                        theme,
                    ))
                    .child(action_button(
                        button(
                            "selection-apply-defaults",
                            "Apply App Settings",
                            Tone::Secondary,
                            theme,
                        )
                        .debug_selector(|| "selection-apply-defaults".into()),
                        true,
                        cx.listener(move |view, _, _, cx| {
                            view.dispatch(
                                SessionIntent::ApplyDefaultAudio {
                                    title_ids: ids.clone(),
                                },
                                cx,
                            );
                        }),
                    ))
                    .child(editor(
                        view,
                        "selection-audio",
                        scene.selected_ids(),
                        &selection.choice,
                        &selection.facts,
                        theme,
                        cx,
                    )),
            ),
        )
        .into_any_element(),
    )
}
