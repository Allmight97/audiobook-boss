use abb_engine::audio::AudioStatus;
use abb_engine::session::{MoveDirection, SessionIntent, TitleSnapshot};
use gpui::{div, prelude::*, px, AnyElement, ClickEvent, Context, SharedString};

use super::audio::{audio_copy, estimate_text, title_panel};
use super::drag::{DragGhost, DraggedTitle};
use super::text::{audio_properties, status_label, title_details};
use super::{click_modifiers, title_extras, Scene, WorkspaceView};
use crate::theme::{color, Theme};
use crate::ui::cover_cache::cover_thumb;
use crate::ui::{action_button, button, chip, muted, Tone};

struct RowFacts {
    index: usize,
    id: String,
    selected: bool,
    locked: bool,
    last: bool,
}

fn info(title: &TitleSnapshot, theme: &Theme) -> AnyElement {
    let anchor = &title.anchor;
    let files = title.sources.len();
    let has_pdf = title
        .sources
        .iter()
        .any(|source| !source.companions.is_empty());
    let single_ready = files == 1 && anchor.probed().is_some();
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
                .items_center()
                .gap(px(6.0))
                .child(
                    div()
                        .font_weight(gpui::FontWeight::SEMIBOLD)
                        .overflow_hidden()
                        .text_ellipsis()
                        .child(SharedString::from(anchor.label.clone())),
                )
                .children((files > 1).then(|| chip(format!("{files} files"), theme)))
                .children(has_pdf.then(|| chip("PDF", theme)))
                .child(chip(status_label(anchor), theme)),
        )
        .child(muted(title_details(title), theme).text_xs())
        .children(single_ready.then(|| muted(audio_properties(anchor), theme).text_xs()))
        .into_any_element()
}

fn audio_badge(
    scene: &Scene,
    title: &TitleSnapshot,
    facts: &RowFacts,
    theme: &Theme,
    cx: &Context<WorkspaceView>,
) -> Option<AnyElement> {
    if matches!(title.anchor.status, AudioStatus::RemovedFinished) {
        return None;
    }
    let audio = scene.audio.titles.get(&facts.id)?;
    let copy = audio_copy(audio);
    let estimate = (!copy.needs_choice)
        .then(|| estimate_text(audio.estimate.as_ref()))
        .flatten();
    let id = facts.id.clone();
    let tone = if copy.needs_choice {
        Tone::Danger
    } else {
        Tone::Ghost
    };
    Some(
        div()
            .flex()
            .flex_col()
            .items_end()
            .child(action_button(
                button(
                    ("audio-badge", facts.index),
                    format!("{} {}", copy.glyph, copy.summary),
                    tone,
                    theme,
                )
                .debug_selector(|| "audio-badge".into()),
                !facts.locked,
                cx.listener(move |view, _, _, cx| view.toggle_audio_panel(&id, cx)),
            ))
            .children(estimate.map(|text| muted(text, theme).text_xs()))
            .into_any_element(),
    )
}

fn controls(facts: &RowFacts, theme: &Theme, cx: &Context<WorkspaceView>) -> AnyElement {
    let (up_id, down_id, remove_id) = (facts.id.clone(), facts.id.clone(), facts.id.clone());
    let index = facts.index;
    div()
        .flex()
        .flex_row()
        .gap(px(2.0))
        .child(action_button(
            button(("move-up", index), "▲", Tone::Ghost, theme)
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
            button(("move-down", index), "▼", Tone::Ghost, theme)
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
            button(("remove", index), "×", Tone::Ghost, theme)
                .debug_selector(move || format!("remove-{index}")),
            !facts.locked,
            cx.listener(move |view, _, _, cx| {
                let input_id = remove_id.clone();
                view.dispatch(SessionIntent::RemoveFile { input_id }, cx);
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
    let cover = cover_thumb(&view.covers, cover_address.as_deref(), 40.0, theme, cx);
    let select = div()
        .id(("title-select", index))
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
        .child(cover)
        .child(info(title, theme));
    let panel = (view.audio_panel.as_deref() == Some(facts.id.as_str()))
        .then(|| scene.audio.titles.get(&facts.id))
        .flatten()
        .map(|audio| title_panel(view, index, &facts.id, audio, theme, cx));
    let fill = if facts.selected {
        theme.bg_hover
    } else {
        theme.bg_panel
    };
    let border = if facts.selected {
        theme.border_focus
    } else {
        theme.border_primary
    };
    let focus_border = color(theme.border_focus);
    let drag_payload = DraggedTitle {
        title_id: facts.id.clone(),
        label: title.anchor.label.clone(),
    };
    let mut card = div()
        .id(("title-card", index))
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
            .children(audio_badge(scene, title, &facts, theme, cx))
            .child(controls(&facts, theme, cx)),
    )
    .children(title_extras::render(view, scene, title, index, theme, cx))
    .children(panel)
    .into_any_element()
}

pub fn render_row(
    view: &WorkspaceView,
    index: usize,
    theme: &Theme,
    cx: &mut Context<WorkspaceView>,
) -> AnyElement {
    let scene = Scene::read(&view.link, cx);
    let count = scene.titles.titles.len();
    let Some(title) = scene.titles.titles.get(index) else {
        return div().into_any_element();
    };
    let facts = RowFacts {
        index,
        id: title.anchor.input_id.clone(),
        selected: scene.selection.selected_indices.contains(&index),
        locked: scene.titles.order_locked,
        last: index + 1 == count,
    };
    div()
        .pb(px(4.0))
        .child(row(view, &scene, title, facts, theme, cx))
        .into_any_element()
}

#[cfg(test)]
#[path = "file_list_tests.rs"]
mod tests;
