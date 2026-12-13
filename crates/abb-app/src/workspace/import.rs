use std::path::PathBuf;

use abb_engine::audio::supported_audio_import_support_text;
use abb_engine::session::SessionIntent;
use gpui::{
    div, prelude::*, px, AnyElement, Context, IntoElement, PathPromptOptions, SharedString,
};

use super::text::notice_text;
use super::{Scene, WorkspaceView, IMPORT_FILES_PROMPT, IMPORT_FOLDER_PROMPT};
use crate::theme::{color, Theme};
use crate::ui::{action_button, button, Tone, BODY_TEXT};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PickKind {
    Files,
    Folder,
}

impl WorkspaceView {
    pub fn import_paths(&self, paths: &[PathBuf], cx: &mut Context<Self>) {
        if paths.is_empty() {
            return;
        }
        let paths = paths
            .iter()
            .map(|path| path.to_string_lossy().into_owned())
            .collect();
        self.dispatch(SessionIntent::Import { paths }, cx);
    }

    pub fn pick_imports(&mut self, kind: PickKind, cx: &mut Context<Self>) {
        let (files, prompt) = match kind {
            PickKind::Files => (true, IMPORT_FILES_PROMPT),
            PickKind::Folder => (false, IMPORT_FOLDER_PROMPT),
        };
        let picked = cx.prompt_for_paths(PathPromptOptions {
            files,
            directories: !files,
            multiple: true,
            prompt: Some(prompt.into()),
        });
        cx.spawn(async move |view, cx| {
            let paths = match picked.await {
                Ok(Ok(Some(paths))) => paths,
                Ok(Ok(None)) | Err(_) => return,
                Ok(Err(error)) => {
                    let message = format!("The file picker did not open: {error}");
                    if view
                        .update(cx, |view, cx| view.link.refuse(message.clone(), cx))
                        .is_err()
                    {
                        log::warn!("{message}");
                    }
                    return;
                }
            };
            if view
                .update(cx, |view, cx| view.import_paths(&paths, cx))
                .is_err()
            {
                log::warn!("Picked files arrived after the window closed");
            }
        })
        .detach();
    }
}

pub fn remote_source_acquire(
    scene: &Scene,
    theme: &Theme,
    cx: &Context<WorkspaceView>,
) -> AnyElement {
    let unlocked = !scene.titles.order_locked;
    action_button(
        button("open-remote-source", "Import", Tone::Primary, theme)
            .debug_selector(|| "open-remote-source".into()),
        unlocked,
        cx.listener(|view, _, window, cx| view.open_remote_source(None, window, cx)),
    )
    .into_any_element()
}

pub fn actions(scene: &Scene, theme: &Theme, cx: &Context<WorkspaceView>) -> impl IntoElement {
    let unlocked = !scene.titles.order_locked;
    div()
        .flex()
        .flex_row()
        .flex_wrap()
        .items_center()
        .gap(px(8.0))
        .child(action_button(
            button("open-settings", "Settings", Tone::Secondary, theme)
                .debug_selector(|| "open-settings".into()),
            true,
            cx.listener(|view, _, window, cx| view.set_settings_open(true, window, cx)),
        ))
        .child(div().flex_1())
        .child(action_button(
            button("add-folder", "Add Folder", Tone::Secondary, theme)
                .debug_selector(|| "add-folder".into()),
            unlocked,
            cx.listener(|view, _, _, cx| view.pick_imports(PickKind::Folder, cx)),
        ))
        .child(action_button(
            button("add-files", "Add Files", Tone::Secondary, theme)
                .debug_selector(|| "add-files".into()),
            unlocked,
            cx.listener(|view, _, _, cx| view.pick_imports(PickKind::Files, cx)),
        ))
        .child(remote_source_acquire(scene, theme, cx))
}

pub fn notice(scene: &Scene, theme: &Theme) -> Option<AnyElement> {
    let text = notice_text(scene.titles.notice.as_ref()?);
    Some(
        div()
            .debug_selector(|| "input-notice".into())
            .flex()
            .flex_col()
            .p(px(8.0))
            .rounded(px(6.0))
            .border_1()
            .border_color(color(theme.text_error))
            .text_sm()
            .children(
                text.lines()
                    .map(|line| div().child(SharedString::from(line.to_string())))
                    .collect::<Vec<_>>(),
            )
            .into_any_element(),
    )
}

pub fn drop_zone(scene: &Scene, theme: &Theme, cx: &Context<WorkspaceView>) -> impl IntoElement {
    let empty = scene.titles.titles.is_empty();
    let zone = div()
        .id("drop-zone")
        .debug_selector(move || {
            if empty {
                "empty-list".into()
            } else {
                "drop-zone".into()
            }
        })
        .flex()
        .flex_col()
        .items_center()
        .justify_center()
        .gap(px(4.0))
        .p(px(if empty { 24.0 } else { 8.0 }))
        .rounded(px(8.0))
        .border_2()
        .border_dashed()
        .border_color(color(if empty {
            theme.accent
        } else {
            theme.border_secondary
        }))
        .bg(color(theme.bg_drag_area))
        .text_size(px(BODY_TEXT))
        .text_center()
        .text_color(color(theme.text_secondary))
        .hover(|style| style.border_color(color(theme.accent)))
        .child("Drop files or folders here, click to choose files, or use Add Folder")
        .child(
            div()
                .text_xs()
                .text_color(color(theme.text_muted))
                .child(SharedString::from(supported_audio_import_support_text())),
        );
    let zone = if empty {
        zone.flex_1().min_h(px(120.0))
    } else {
        zone.flex_none()
    };
    action_button(
        zone,
        !scene.titles.order_locked,
        cx.listener(|view, _, _, cx| view.pick_imports(PickKind::Files, cx)),
    )
}
