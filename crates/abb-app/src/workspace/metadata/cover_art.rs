use std::path::Path;

use abb_engine::session::{CoverNotice, MetadataSnapshot, SessionIntent};
use gpui::{div, prelude::*, px, App, ExternalPaths, IntoElement, PathPromptOptions, Window};

use crate::theme::Theme;
use crate::ui::cover_cache::cover_thumb;
use crate::ui::{action_button, button, muted, section_header, Tone};

use super::MetadataPanel;

pub(super) fn render(
    panel: &MetadataPanel,
    metadata: &MetadataSnapshot,
    theme: &Theme,
    _window: &mut Window,
    cx: &mut gpui::Context<MetadataPanel>,
) -> impl IntoElement {
    let has_cover = metadata.cover.image.is_some();
    let loading = metadata.cover.loading;
    div()
        .flex()
        .flex_col()
        .gap(px(6.0))
        .child(section_header("Cover Art"))
        .child(
            div()
                .on_drop(cx.listener(|panel, paths: &ExternalPaths, _, cx| {
                    panel.dispatch(
                        SessionIntent::LoadCoverFromDrop {
                            paths: paths
                                .paths()
                                .iter()
                                .map(|path| path.to_string_lossy().into_owned())
                                .collect(),
                        },
                        cx,
                    );
                }))
                .child(cover_thumb(
                    &panel.covers,
                    metadata.cover.image.as_deref(),
                    160.0,
                    theme,
                    cx,
                )),
        )
        .children(
            metadata
                .cover
                .image
                .is_none()
                .then(|| muted("No cover", theme)),
        )
        .child(
            div()
                .flex()
                .flex_row()
                .gap(px(6.0))
                .child(action_button(
                    button("cover-load", "Load Image", Tone::Secondary, theme),
                    !loading,
                    cx.listener(|panel, _, _, cx| panel.pick_cover(cx)),
                ))
                .child(action_button(
                    button("cover-paste", "Paste", Tone::Secondary, theme),
                    !loading,
                    cx.listener(|panel, _, _, cx| panel.paste_cover(cx)),
                ))
                .child(action_button(
                    button("cover-clear", "Clear", Tone::Danger, theme)
                        .debug_selector(|| "cover-clear".into()),
                    has_cover,
                    cx.listener(|panel, _, _, cx| panel.dispatch(SessionIntent::ClearCover, cx)),
                )),
        )
        .child(
            div()
                .flex()
                .flex_row()
                .gap(px(6.0))
                .child(panel.cover_url.render(theme))
                .child(action_button(
                    button("cover-load-url", "Load URL", Tone::Secondary, theme),
                    !loading,
                    cx.listener(|panel, _, _, cx| {
                        let url = panel.cover_url.value(cx).to_string();
                        panel.dispatch(SessionIntent::LoadCoverFromUrl { url }, cx);
                    }),
                )),
        )
        .children(
            metadata
                .cover
                .notice
                .as_ref()
                .map(|notice| muted(cover_notice(notice), theme)),
        )
}

impl MetadataPanel {
    pub(super) fn dispatch(&self, intent: SessionIntent, cx: &mut App) {
        self.link.dispatch_session(intent, cx).detach();
    }

    pub(super) fn pick_cover(&mut self, cx: &mut gpui::Context<Self>) {
        let picked = cx.prompt_for_paths(PathPromptOptions {
            files: true,
            directories: false,
            multiple: false,
            prompt: Some("Load Cover Image".into()),
        });
        cx.spawn(async move |panel, cx| match picked.await {
            Ok(Ok(Some(paths))) => {
                if let Some(path) = paths.into_iter().next() {
                    let path = path.to_string_lossy().into_owned();
                    if let Err(error) = panel.update(cx, |panel, cx| {
                        panel.dispatch(SessionIntent::LoadCoverFromFile { path }, cx)
                    }) {
                        log::warn!("Picked cover arrived after its window closed: {error}");
                    }
                }
            }
            Ok(Ok(None)) => {}
            Ok(Err(error)) => picker_refusal(
                &panel,
                cx,
                format!("The cover picker did not open: {error}"),
            ),
            Err(error) => picker_refusal(&panel, cx, format!("The cover picker failed: {error}")),
        })
        .detach();
    }

    pub(super) fn paste_cover(&self, cx: &mut App) {
        let text = cx.read_from_clipboard().and_then(|item| {
            item.entries.into_iter().find_map(|entry| match entry {
                gpui::ClipboardEntry::String(text) => Some(text.text),
                gpui::ClipboardEntry::Image(_) | gpui::ClipboardEntry::ExternalPaths(_) => None,
            })
        });
        let Some(text) = text
            .map(|text| text.trim().to_string())
            .filter(|text| !text.is_empty())
        else {
            self.link.refuse(
                "Clipboard does not contain a cover URL or image path.".into(),
                cx,
            );
            return;
        };
        if text.starts_with("http://") || text.starts_with("https://") {
            self.dispatch(SessionIntent::LoadCoverFromUrl { url: text }, cx);
        } else if Path::new(&text).is_file() {
            self.dispatch(SessionIntent::LoadCoverFromFile { path: text }, cx);
        } else {
            self.link.refuse(
                "Clipboard does not contain a cover URL or image path.".into(),
                cx,
            );
        }
    }
}

fn picker_refusal(
    panel: &gpui::WeakEntity<MetadataPanel>,
    cx: &mut gpui::AsyncApp,
    message: String,
) {
    if let Err(error) = panel.update(cx, |panel, cx| panel.link.refuse(message.clone(), cx)) {
        log::warn!("{message}; window update failed: {error}");
    }
}

fn cover_notice(notice: &CoverNotice) -> String {
    match notice {
        CoverNotice::UrlRequired => "Paste an image URL first.".into(),
        CoverNotice::NotAnImageUrl => "This is not an image URL.".into(),
        CoverNotice::LoadedFromUrl => "Cover art loaded from URL.".into(),
        CoverNotice::NoTitleForCover => "Select one usable title to set its cover.".into(),
        CoverNotice::LoadFailed { error } => error.message.clone(),
    }
}
