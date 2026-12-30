use abb_engine::remote_source::{RemoteTitle, RemoteUiIntent};
use gpui::{div, prelude::*, px, relative, AnyElement, Context, FontWeight, SharedString};
use gpui_base::{Button, Checkbox, CheckboxState};

use super::RemoteSourceModal;
use crate::theme::{color, Theme};
use crate::ui::cover_cache::cover_thumb;
use crate::ui::press::pressable;
use crate::ui::{
    action_button, button, check_box, compact, focus_ring, said, Ring, Tone, LINE_HEIGHT,
};

pub const TITLE_ROW_PITCH: f32 = 70.0;
pub const TITLE_LIST_MAX_HEIGHT: f32 = 420.0;
const TITLE_ROW_GAP: f32 = 6.0;

#[derive(Debug, Clone, Copy)]
pub struct TitleRowState {
    pub index: usize,
    pub count: usize,
    pub selected: bool,
    pub include_pdf: bool,
    pub busy: bool,
}

pub fn render_title_row(
    view: &RemoteSourceModal,
    title: &RemoteTitle,
    state: TitleRowState,
    theme: &Theme,
    cx: &mut Context<RemoteSourceModal>,
) -> AnyElement {
    let acquirable = title.availability.acquirable();
    let cover = cover_thumb(
        &view.covers,
        title.cover.as_deref(),
        &title.title,
        48.0,
        theme,
        cx,
    );
    let title_id = title.title_id.clone();
    let availability = (!acquirable).then(|| {
        let mut note = title.availability.label().to_string();
        if let Some(detail) = title.availability.detail() {
            note.push_str(" · ");
            note.push_str(detail);
        }
        one_line(note, theme.text_muted).text_xs()
    });
    let main = focus_ring(
        Button::new(("remote-title-toggle", state.index)),
        Ring::Inside,
        theme,
    )
    .accessibility_id(format!("remote-title-toggle-{}", state.index))
    .accessibility_label(title.title.clone())
    .aria_selected(state.selected)
    .aria_position_in_set(state.index + 1)
    .aria_size_of_set(state.count)
    .line_height(relative(LINE_HEIGHT))
    .items_start()
    .justify_start()
    .flex_1()
    .min_w(px(0.0))
    .flex()
    .flex_col()
    .gap(px(2.0))
    .child(
        one_line(title.title.clone(), theme.text_primary)
            .text_sm()
            .font_weight(FontWeight::SEMIBOLD),
    )
    .child(one_line(title.authors.join(", "), theme.text_secondary).text_xs())
    .children(availability);
    let main = action_button(
        main.cursor_pointer(),
        acquirable,
        cx.listener(move |view, _, _, cx| {
            view.dispatch_remote(
                RemoteUiIntent::ToggleTitle {
                    title_id: title_id.clone(),
                },
                cx,
            );
        }),
    );
    let pdf_actions = title.supplemental_pdf_available.then(|| {
        pdf_controls(
            state.index,
            title,
            state.include_pdf,
            acquirable,
            state.busy,
            theme,
            cx,
        )
    });
    let border = if state.selected {
        theme.border_focus
    } else {
        theme.border_primary
    };
    let bg = if state.selected {
        theme.bg_selected
    } else {
        theme.bg_input
    };
    div()
        .id(SharedString::from(title.title_id.clone()))
        .h(px(TITLE_ROW_PITCH))
        .pb(px(TITLE_ROW_GAP))
        .child(
            div()
                .debug_selector(|| "remote-title-row".into())
                .h_full()
                .flex()
                .flex_row()
                .items_center()
                .gap(px(12.0))
                .px(px(10.0))
                .rounded(px(8.0))
                .border_1()
                .border_color(color(border))
                .bg(color(bg))
                .child(cover)
                .child(main)
                .children(pdf_actions),
        )
        .into_any_element()
}

fn one_line(text: String, tone: u32) -> gpui::Div {
    div()
        .w_full()
        .truncate()
        .text_color(color(tone))
        .child(said(text))
}

fn pdf_controls(
    index: usize,
    title: &RemoteTitle,
    include_pdf: bool,
    acquirable: bool,
    busy: bool,
    theme: &Theme,
    cx: &Context<RemoteSourceModal>,
) -> AnyElement {
    let toggle_id = title.title_id.clone();
    let save_id = title.title_id.clone();
    let on_toggle = cx.listener(move |view, _: &(), _, cx| {
        view.dispatch_remote(
            RemoteUiIntent::TogglePdf {
                title_id: toggle_id.clone(),
            },
            cx,
        );
    });
    let checkbox = Checkbox::new(("remote-title-pdf", index));
    let checkbox = if acquirable {
        pressable(checkbox)
    } else {
        checkbox
    };
    let pdf_checkbox = focus_ring(checkbox, Ring::Inside, theme)
        .checked(include_pdf)
        .disabled(!acquirable)
        .accessibility_label(format!("Include PDF for {}", title.title))
        .accessibility_id(format!("remote-title-pdf-{index}"))
        .on_change(move |_: CheckboxState, _, window, cx| on_toggle(&(), window, cx))
        .flex()
        .flex_row()
        .items_center()
        .gap(px(4.0))
        .when(acquirable, |el| el.cursor_pointer())
        .when(!acquirable, |el| el.opacity(0.5))
        .child(check_box(include_pdf, theme))
        .child(div().text_xs().child("PDF"));
    div()
        .flex_none()
        .flex()
        .flex_row()
        .items_center()
        .gap(px(6.0))
        .child(pdf_checkbox)
        .child(action_button(
            compact(button(
                ("remote-save-pdf", index),
                "Save PDF",
                Tone::Secondary,
                theme,
            ))
            .accessibility_label(format!("Save PDF for {}", title.title)),
            acquirable && !busy,
            cx.listener(move |view, _, _, cx| {
                view.dispatch_remote(
                    RemoteUiIntent::SavePdf {
                        title_id: save_id.clone(),
                    },
                    cx,
                );
            }),
        ))
        .into_any_element()
}
