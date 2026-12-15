use abb_engine::session::AudioSnapshot;
use gpui::{div, prelude::*, AnyElement, Context, SharedString};

use super::{section, AppSettingsModal};
use crate::theme::{color, Theme};
use crate::ui::muted;
use crate::workspace::default_audio::{refusal_text, Editor};

pub(super) fn render(
    view: &AppSettingsModal,
    audio: &AudioSnapshot,
    theme: &Theme,
    cx: &Context<AppSettingsModal>,
) -> AnyElement {
    let editor = Editor {
        mixed: &[],
        prefix: "settings-audio",
        link: &view.link,
        open: view.open_menu.as_deref(),
        toggle: &|id| view.menu_toggle(id, cx),
        label: muted,
        theme,
    };
    section("Audio defaults")
        .debug_selector(|| "app-settings-audio-defaults".into())
        .child(muted(
            "Used for newly imported titles. Existing titles keep their settings.",
            theme,
        ))
        .children(audio.refusal.as_ref().map(|refusal| {
            div()
                .debug_selector(|| "app-settings-audio-refusal".into())
                .text_sm()
                .text_color(color(theme.text_error))
                .child(SharedString::from(refusal_text(refusal)))
        }))
        .children(editor.rows(audio))
        .into_any_element()
}
