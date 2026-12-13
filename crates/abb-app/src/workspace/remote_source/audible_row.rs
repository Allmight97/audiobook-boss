use abb_engine::remote_source::{RemoteTitle, RemoteUiIntent};
use gpui::{div, prelude::*, px, AnyElement, Context, FontWeight, SharedString};
use gpui_base::{Checkbox, CheckboxState};

use super::RemoteSourceModal;
use crate::theme::{color, Theme};
use crate::ui::cover_cache::cover_thumb;
use crate::ui::{action_button, button, muted, Tone};

pub struct TitleRowState {
    pub index: usize,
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
    let acquirable = title.availability.acquirable;
    let cover = cover_thumb(&view.covers, title.cover.as_deref(), 44.0, theme, cx);
    let title_id = title.title_id.clone();
    let mut main = div()
        .id(("remote-title-toggle", state.index))
        .flex_1()
        .min_w(px(0.0))
        .flex()
        .flex_col()
        .gap(px(2.0))
        .child(
            div()
                .text_sm()
                .font_weight(FontWeight::SEMIBOLD)
                .child(SharedString::from(title.title.clone())),
        )
        .child(muted(title.authors.join(", "), theme));
    if !acquirable {
        main = main.child(
            div()
                .text_xs()
                .text_color(color(theme.text_muted))
                .child(SharedString::from(title.availability.label.clone())),
        );
        if let Some(detail) = &title.availability.detail {
            main = main.child(
                div()
                    .text_xs()
                    .text_color(color(theme.text_muted))
                    .child(SharedString::from(detail.clone())),
            );
        }
    }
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
            &title.title_id,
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
        theme.bg_hover
    } else {
        theme.bg_panel
    };
    div()
        .flex()
        .flex_row()
        .items_center()
        .gap(px(10.0))
        .p(px(8.0))
        .rounded(px(6.0))
        .border_1()
        .border_color(color(border))
        .bg(color(bg))
        .child(cover)
        .child(main)
        .children(pdf_actions)
        .into_any_element()
}

fn pdf_controls(
    index: usize,
    title_id: &str,
    include_pdf: bool,
    acquirable: bool,
    busy: bool,
    theme: &Theme,
    cx: &Context<RemoteSourceModal>,
) -> AnyElement {
    let toggle_id = title_id.to_string();
    let save_id = title_id.to_string();
    let on_toggle = cx.listener(move |view, _: &(), _, cx| {
        view.dispatch_remote(
            RemoteUiIntent::TogglePdf {
                title_id: toggle_id.clone(),
            },
            cx,
        );
    });
    let pdf_checkbox = Checkbox::new(("remote-title-pdf", index))
        .checked(include_pdf)
        .disabled(!acquirable)
        .accessibility_label("PDF")
        .on_change(move |_: CheckboxState, _, window, cx| on_toggle(&(), window, cx))
        .flex()
        .flex_row()
        .items_center()
        .gap(px(4.0))
        .when(acquirable, |el| el.cursor_pointer())
        .when(!acquirable, |el| el.opacity(0.5))
        .child(
            div()
                .size(px(14.0))
                .flex()
                .items_center()
                .justify_center()
                .rounded(px(3.0))
                .border_1()
                .border_color(color(theme.border_secondary))
                .text_xs()
                .child(if include_pdf { "✓" } else { "" }),
        )
        .child(div().text_xs().child("PDF"));
    div()
        .flex_none()
        .flex()
        .flex_row()
        .items_center()
        .gap(px(6.0))
        .child(pdf_checkbox)
        .child(action_button(
            button(
                ("remote-save-pdf", index),
                "Save PDF",
                Tone::Secondary,
                theme,
            ),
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
