use abb_engine::session::AudioSnapshot;
use gpui::{div, prelude::*, px, AnyElement, Context};

use super::panel::OutputAndTagsPanel;
use crate::theme::{color, Theme};
use crate::ui::{action_button, button, compact, field_label, muted, said, Tone, LABEL_TEXT};
use crate::workspace::default_audio::{refusal_text, summary_text, Editor};

pub(super) fn render(
    view: &OutputAndTagsPanel,
    audio: &AudioSnapshot,
    theme: &Theme,
    cx: &Context<OutputAndTagsPanel>,
) -> AnyElement {
    let open = view.encoder_open;
    let header = div()
        .flex()
        .flex_row()
        .items_center()
        .gap(px(8.0))
        .child(field_label("Default Audio / Encoder", theme))
        .child(
            muted(summary_text(audio), theme)
                .flex_1()
                .min_w(px(0.0))
                .truncate(),
        )
        .child(action_button(
            compact(button(
                "encoder-toggle",
                if open { "Done" } else { "Edit" },
                Tone::Secondary,
                theme,
            ))
            .accessibility_label(if open {
                "Done editing audio defaults"
            } else {
                "Edit audio defaults"
            })
            .debug_selector(|| "encoder-toggle".into()),
            true,
            cx.listener(|view, _, _, cx| {
                view.encoder_open = !view.encoder_open;
                cx.notify();
            }),
        ));
    let section = div()
        .debug_selector(|| "encoder-settings-panel".into())
        .flex()
        .flex_col()
        .gap(px(6.0))
        .pt(px(8.0))
        .border_t_1()
        .border_color(color(theme.border_primary))
        .child(header)
        .children(audio.refusal.as_ref().map(|refusal| {
            div()
                .debug_selector(|| "audio-edit-refusal".into())
                .text_size(px(LABEL_TEXT))
                .text_color(color(theme.text_error))
                .child(said(refusal_text(refusal)))
        }));
    if !open {
        return section.into_any_element();
    }
    let editor = Editor {
        mixed: &[],
        prefix: "enc",
        link: &view.link,
        open: view.open_menu.as_deref(),
        toggle: &|id| view.menu_toggle(id, cx),
        label: field_label,
        theme,
    };
    section.children(editor.rows(audio)).into_any_element()
}
