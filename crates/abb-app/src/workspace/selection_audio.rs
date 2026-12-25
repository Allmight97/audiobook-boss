use abb_engine::session::{AutoOutcome, AutoReading};
use gpui::{anchored, div, point, prelude::*, px, AnyElement, Context, Edges, Role};

use super::audio::{apply_defaults_link, editor_rows};
use super::{Scene, WorkspaceView};
use crate::theme::{color, Theme};
use crate::ui::{
    action_button, button, compact, icon_button, muted, overlay, panel, said, Layer, Tone,
};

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
        .aria_expanded(view.selection_audio_open)
        .debug_selector(|| "selection-audio".into()),
        !scene.titles.order_locked,
        cx.listener(|view, _, window, cx| {
            view.audio_trigger = window.focused(cx);
            view.toggle_selection_audio(cx)
        }),
    );
    let open = view.selection_audio_open && !scene.titles.order_locked;
    let popover = open
        .then(|| selection_panel(view, scene, count, theme, cx))
        .flatten();
    Some(
        div()
            .relative()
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
    let heading = format!("Audio for {count} selected titles");
    Some(
        overlay(
            panel(theme)
                .id("selection-audio-panel")
                .role(Role::Group)
                .aria_label(heading.clone())
                .debug_selector(|| "selection-audio-panel".into())
                .occlude()
                .w(px(380.0))
                .border_color(color(theme.border_secondary))
                .shadow_md()
                .on_mouse_down_out(cx.listener(|view, _, _, cx| {
                    if view.open_menu.is_none() {
                        view.close_selection_audio(cx);
                    }
                }))
                .child(
                    div()
                        .flex()
                        .flex_row()
                        .items_center()
                        .justify_between()
                        .gap(px(8.0))
                        .child(
                            div()
                                .font_weight(gpui::FontWeight::SEMIBOLD)
                                .child(said(heading.clone())),
                        )
                        .child(action_button(
                            compact(icon_button(
                                "selection-audio-close",
                                "×",
                                "Close audio settings",
                                Tone::Ghost,
                                theme,
                            ))
                            .debug_selector(|| "selection-audio-close".into()),
                            true,
                            cx.listener(|view, _, _, cx| view.close_selection_audio(cx)),
                        )),
                )
                .child(muted(
                    "Changes apply to these titles. Other settings stay as they are.",
                    theme,
                ))
                .child(apply_defaults_link(
                    "selection-apply-defaults",
                    "selection-apply-defaults",
                    ids,
                    theme,
                    cx,
                ))
                .children(editor_rows(
                    view,
                    "selection-audio",
                    scene.selected_ids(),
                    (&selection.choice, &selection.facts, &selection.mixed),
                    theme,
                    cx,
                ))
                .children(
                    auto_hint(&selection.auto_sample_rate, "Hz").map(|text| muted(text, theme)),
                )
                .children(
                    auto_hint(&selection.auto_channels, "channels").map(|text| muted(text, theme)),
                )
                .children(
                    selection
                        .facts
                        .downmix_warning
                        .then(|| muted("Multichannel audio will be downmixed.", theme)),
                ),
            Layer::Popup(
                anchored()
                    .offset(point(px(0.0), px(34.0)))
                    .snap_to_window_with_margin(Edges::all(px(12.0))),
            ),
            theme,
        )
        .into_any_element(),
    )
}

fn auto_hint(reading: &AutoReading, unit: &str) -> Option<String> {
    if let Some(problem) = &reading.problem {
        return Some(problem.clone());
    }
    match reading.outcome {
        AutoOutcome::Unresolved => None,
        AutoOutcome::Value { value } => Some(format!("Auto · {value} {unit}")),
        AutoOutcome::Differs => Some(
            if unit == "Hz" {
                "Automatic sample rates differ by title."
            } else {
                "Automatic channel counts differ by title."
            }
            .into(),
        ),
    }
}
