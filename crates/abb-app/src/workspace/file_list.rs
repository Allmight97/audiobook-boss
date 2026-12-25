use abb_engine::audio::AudioStatus;
use abb_engine::session::{MoveDirection, SessionIntent, TitleSnapshot};
use gpui::{div, prelude::*, px, AnyElement, ClickEvent, Context, Role, SharedString};

use super::audio::{audio_copy, estimate_text, title_panel};
use super::drag::{DragGhost, DraggedTitle};
use super::text::{audio_properties, title_details};
use super::{click_modifiers, title_extras, Scene, WorkspaceView};
use crate::theme::{color, Theme};
use crate::ui::cover_cache::cover_thumb;
use crate::ui::press::pressable;
use crate::ui::{action_button, chip, icon_button, muted, row_control, said, Tone};

struct RowFacts {
    index: usize,
    id: String,
    label: String,
    selected: bool,
    locked: bool,
    last: bool,
}

fn status_mark(status: &AudioStatus, theme: &Theme) -> AnyElement {
    let (glyph, name, tone) = match status {
        AudioStatus::Failed { .. } => ("✗", "Failed", theme.text_error),
        AudioStatus::Ready(_) | AudioStatus::RemovedFinished => ("✓", "Ready", theme.text_success),
    };
    div()
        .id("title-status-mark")
        .role(Role::Image)
        .aria_label(name)
        .debug_selector(|| "title-status-mark".into())
        .flex_none()
        .w(px(14.0))
        .flex()
        .items_center()
        .justify_center()
        .text_sm()
        .font_weight(gpui::FontWeight::BOLD)
        .text_color(color(tone))
        .child(glyph)
        .into_any_element()
}

fn drag_grip(locked: bool, theme: &Theme) -> AnyElement {
    let grip = div()
        .debug_selector(|| "drag-grip".into())
        .flex_none()
        .w(px(14.0))
        .flex()
        .items_center()
        .justify_center()
        .text_sm()
        .text_color(color(theme.text_muted))
        .child("⋮⋮");
    if locked {
        grip.opacity(0.3).into_any_element()
    } else {
        grip.cursor_grab().into_any_element()
    }
}

fn audio_inline(
    view: &WorkspaceView,
    scene: &Scene,
    title: &TitleSnapshot,
    facts: &RowFacts,
    theme: &Theme,
    cx: &Context<WorkspaceView>,
) -> Option<(AnyElement, Option<String>)> {
    if matches!(title.anchor.status, AudioStatus::RemovedFinished) {
        return None;
    }
    let audio = scene.audio.titles.get(&facts.id)?;
    let copy = audio_copy(audio);
    let estimate = (!copy.needs_choice)
        .then(|| estimate_text(audio.estimate.as_ref()))
        .flatten();
    let id = facts.id.clone();
    let (border, fg) = if copy.needs_choice {
        (theme.text_error, theme.text_error)
    } else if copy.kept {
        (theme.text_success, theme.text_success)
    } else {
        (theme.border_secondary, theme.text_secondary)
    };
    let hover_bg = color(theme.bg_hover);
    let hover_fg = color(theme.text_primary);
    let trigger = div()
        .id("audio-badge")
        .debug_selector(|| "audio-badge".into())
        .flex_none()
        .size(px(20.0))
        .flex()
        .items_center()
        .justify_center()
        .rounded_full()
        .border_1()
        .border_color(color(border))
        .text_xs()
        .font_weight(gpui::FontWeight::SEMIBOLD)
        .text_color(color(fg))
        .aria_expanded(view.audio_panel.as_deref() == Some(facts.id.as_str()))
        .child(copy.glyph);
    let name = format!("Audio settings for {}", facts.label);
    let trigger = if facts.locked {
        trigger.opacity(0.4)
    } else {
        trigger
            .cursor_pointer()
            .hover(move |style| style.bg(hover_bg).text_color(hover_fg))
            .on_click(cx.listener(move |view, _, window, cx| {
                cx.stop_propagation();
                view.audio_trigger = window.focused(cx);
                view.toggle_audio_panel(&id, cx);
            }))
    };
    let trigger = row_control(
        trigger,
        format!("audio-badge-{}", facts.index),
        name,
        !facts.locked,
        theme,
    );
    let popover = (view.audio_panel.as_deref() == Some(facts.id.as_str()))
        .then(|| title_panel(view, facts.index, &facts.id, audio, theme, cx));
    let badge = div()
        .flex_none()
        .flex()
        .flex_row()
        .items_center()
        .gap(px(5.0))
        .child(
            div()
                .relative()
                .flex_none()
                .child(trigger)
                .children(popover),
        )
        .child(
            div()
                .text_xs()
                .whitespace_nowrap()
                .text_color(color(if copy.needs_choice {
                    theme.text_error
                } else {
                    theme.text_muted
                }))
                .child(said(copy.summary)),
        )
        .into_any_element();
    Some((badge, estimate))
}

fn info(
    view: &WorkspaceView,
    scene: &Scene,
    title: &TitleSnapshot,
    facts: &RowFacts,
    theme: &Theme,
    cx: &Context<WorkspaceView>,
) -> AnyElement {
    let anchor = &title.anchor;
    let files = title.sources.len();
    let has_pdf = title
        .sources
        .iter()
        .any(|source| !source.companions.is_empty());
    let single_ready = files == 1 && anchor.probed().is_some();
    let index = facts.index;
    let (badge, estimate) = match audio_inline(view, scene, title, facts, theme, cx) {
        Some((badge, estimate)) => (Some(badge), estimate),
        None => (None, None),
    };
    div()
        .flex_1()
        .min_w(px(0.0))
        .flex()
        .flex_col()
        .gap(px(2.0))
        .child(
            div()
                .flex()
                .flex_row()
                .flex_wrap()
                .items_center()
                .gap(px(6.0))
                .child(
                    div()
                        .debug_selector(move || format!("title-label-{index}"))
                        .font_weight(gpui::FontWeight::SEMIBOLD)
                        .truncate()
                        .child(said(anchor.label.clone())),
                )
                .children((files > 1).then(|| chip(format!("{files} files"), theme)))
                .children(has_pdf.then(|| chip("PDF", theme)))
                .children(badge),
        )
        .children(estimate.map(|text| muted(text, theme).text_xs()))
        .child(
            muted(title_details(title), theme)
                .debug_selector(move || format!("title-details-{index}"))
                .text_xs()
                .truncate(),
        )
        .children(single_ready.then(|| muted(audio_properties(anchor), theme).text_xs()))
        .into_any_element()
}

fn controls(facts: &RowFacts, theme: &Theme, cx: &Context<WorkspaceView>) -> AnyElement {
    let (up_id, down_id, remove_id) = (facts.id.clone(), facts.id.clone(), facts.id.clone());
    let index = facts.index;
    let label = &facts.label;
    div()
        .flex()
        .flex_row()
        .gap(px(2.0))
        .child(action_button(
            icon_button(
                "move-up",
                "▲",
                format!("Move {label} up"),
                Tone::Ghost,
                theme,
            )
            .accessibility_id(format!("move-up-{index}"))
            .debug_selector(move || format!("move-up-{index}")),
            index > 0 && !facts.locked,
            cx.listener(move |view, _, _, cx| {
                let title_id = up_id.clone();
                view.dispatch(
                    SessionIntent::MoveFile {
                        title_id,
                        direction: MoveDirection::Up,
                    },
                    cx,
                );
            }),
        ))
        .child(action_button(
            icon_button(
                "move-down",
                "▼",
                format!("Move {label} down"),
                Tone::Ghost,
                theme,
            )
            .accessibility_id(format!("move-down-{index}"))
            .debug_selector(move || format!("move-down-{index}")),
            !facts.last && !facts.locked,
            cx.listener(move |view, _, _, cx| {
                let title_id = down_id.clone();
                let direction = MoveDirection::Down;
                view.dispatch(
                    SessionIntent::MoveFile {
                        title_id,
                        direction,
                    },
                    cx,
                );
            }),
        ))
        .child(action_button(
            icon_button("remove", "×", format!("Remove {label}"), Tone::Ghost, theme)
                .accessibility_id(format!("remove-{index}"))
                .debug_selector(move || format!("remove-{index}")),
            !facts.locked,
            cx.listener(move |view, _, _, cx| {
                let input_id = remove_id.clone();
                view.dispatch(
                    SessionIntent::RemoveTitles {
                        title_ids: vec![input_id],
                    },
                    cx,
                );
            }),
        ))
        .into_any_element()
}

fn row(
    view: &WorkspaceView,
    scene: &Scene,
    title: &TitleSnapshot,
    facts: RowFacts,
    theme: &Theme,
    cx: &mut Context<WorkspaceView>,
) -> AnyElement {
    let index = facts.index;
    let cover_address = title
        .anchor
        .probed()
        .and_then(|probed| probed.cover.clone());
    let cover = cover_thumb(
        &view.covers,
        cover_address.as_deref(),
        &facts.label,
        40.0,
        theme,
        cx,
    );
    let select = pressable(div().id("title-select"))
        .role(Role::ListBoxOption)
        .accessibility_id(format!("title-row-{index}"))
        .aria_label(facts.label.clone())
        .aria_selected(facts.selected)
        .aria_position_in_set(index + 1)
        .aria_size_of_set(scene.titles.titles.len())
        .debug_selector(move || format!("title-row-{index}"))
        .flex_1()
        .min_w(px(0.0))
        .flex()
        .flex_row()
        .items_center()
        .gap(px(8.0))
        .cursor_pointer()
        .on_click(cx.listener(move |view, event: &ClickEvent, window, cx| {
            view.select_title(index, click_modifiers(event), window, cx);
        }))
        .child(drag_grip(facts.locked, theme))
        .child(cover)
        .child(status_mark(&title.anchor.status, theme))
        .child(info(view, scene, title, &facts, theme, cx));
    let fill = if facts.selected {
        theme.bg_selected
    } else {
        theme.bg_panel
    };
    let border = if facts.selected {
        theme.accent
    } else {
        theme.border_primary
    };
    let focus_border = color(theme.border_focus);
    let drag_payload = DraggedTitle {
        title_id: facts.id.clone(),
        label: title.anchor.label.clone(),
    };
    let mut card = div()
        .id(SharedString::from(facts.id.clone()))
        .debug_selector(|| "title-row".into())
        .flex_none()
        .flex()
        .flex_col()
        .gap(px(6.0))
        .p(px(8.0))
        .rounded(px(6.0))
        .border_1()
        .border_color(color(border))
        .bg(color(fill));
    if facts.selected {
        card = card.border_l(px(3.0));
    }
    if !facts.locked {
        card = card
            .on_drag(drag_payload, |dragged, _, _, cx| {
                let label = dragged.label.clone();
                cx.new(|_| DragGhost::new(label))
            })
            .drag_over::<DraggedTitle>(move |style, _, _, _| style.border_color(focus_border))
            .on_drop(cx.listener(move |view, dragged: &DraggedTitle, _, cx| {
                view.reorder_title(dragged.title_id.clone(), index, cx);
            }));
    }
    card.child(
        div()
            .flex()
            .flex_row()
            .items_center()
            .gap(px(6.0))
            .child(select)
            .child(controls(&facts, theme, cx)),
    )
    .children(title_extras::render(view, scene, title, index, theme, cx))
    .into_any_element()
}

pub fn render_row(
    view: &WorkspaceView,
    scene: &Scene,
    index: usize,
    theme: &Theme,
    cx: &mut Context<WorkspaceView>,
) -> AnyElement {
    let count = scene.titles.titles.len();
    let Some(title) = scene.titles.titles.get(index) else {
        return div().into_any_element();
    };
    let facts = RowFacts {
        index,
        id: title.anchor.input_id.clone(),
        label: title.anchor.label.clone(),
        selected: scene.selection.selected_indices.contains(&index),
        locked: scene.titles.order_locked,
        last: index + 1 == count,
    };
    div()
        .pb(px(4.0))
        .child(row(view, scene, title, facts, theme, cx))
        .into_any_element()
}

#[cfg(test)]
#[path = "file_list_tests.rs"]
mod tests;
