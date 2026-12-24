use abb_engine::session::CoverEdit;
use abb_engine::session::{CoverNotice, MetadataSnapshot, SessionIntent};
use gpui::{
    div, img, prelude::*, px, App, ExternalPaths, IntoElement, ObjectFit, PathPromptOptions, Role,
    StyledImage,
};

use crate::theme::{alpha_color, color, Theme};
use crate::ui::cover_cache::CoverEntry;
use crate::ui::{
    action_button, button, compact, field_label, focus_ring, focusable, muted, said, Ring, Tone,
    BODY_TEXT, LINE_HEIGHT,
};
use gpui_base::Button;

use super::MetadataPanel;

fn cover_content(entry: Option<CoverEntry>, loading: bool, theme: &Theme) -> gpui::AnyElement {
    let failed = matches!(entry, Some(CoverEntry::Failed));
    match entry {
        Some(CoverEntry::Ready(image)) => img(image)
            .debug_selector(|| "metadata-cover-image".into())
            .size_full()
            .rounded(px(6.0))
            .object_fit(ObjectFit::Cover)
            .into_any_element(),
        _ => div()
            .debug_selector(|| "cover-fallback".into())
            .size_full()
            .flex()
            .items_center()
            .justify_center()
            .p(px(12.0))
            .text_size(px(BODY_TEXT))
            .text_center()
            .text_color(color(theme.text_muted))
            .child(said(if loading {
                "Loading…"
            } else if failed {
                "Cover could not be shown"
            } else {
                "Click or Drag Image"
            }))
            .into_any_element(),
    }
}

fn cover_box(
    panel: &MetadataPanel,
    metadata: &MetadataSnapshot,
    theme: &Theme,
    cx: &mut gpui::Context<MetadataPanel>,
) -> impl IntoElement {
    let binding = metadata.binding;
    let loading = metadata.cover.loading;
    let accent = color(theme.accent);
    let hover_bg = color(theme.bg_hover);
    let entry = metadata.cover.image.as_deref().map(|address| {
        panel
            .covers
            .update(cx, |cache, cx| cache.request(address, cx))
    });
    let content = cover_content(entry, loading, theme);
    let has_cover = metadata.cover.image.is_some();
    let scrim = alpha_color(theme.scrim_surface);
    let scrim_hover = alpha_color(theme.scrim_hover);
    let clear = has_cover.then(|| {
        let clear = div()
            .id("cover-clear")
            .debug_selector(|| "cover-clear".into())
            .absolute()
            .top(px(6.0))
            .right(px(6.0))
            .size(px(26.0))
            .flex()
            .items_center()
            .justify_center()
            .rounded_full()
            .bg(scrim)
            .text_color(color(theme.text_inverse))
            .text_xs()
            .cursor_pointer()
            .hover(move |style| style.bg(scrim_hover))
            .on_click(cx.listener(move |panel, _, _, cx| {
                cx.stop_propagation();
                panel.dispatch(
                    SessionIntent::EditCover {
                        binding,
                        edit: CoverEdit::Clear,
                    },
                    cx,
                );
            }))
            .child("✕");
        focusable(clear, Role::Button, "Remove cover", theme)
    });
    let area = focus_ring(Button::new("cover-art-area"), Ring::Inside, theme)
        .accessibility_id("cover-art-area")
        .accessibility_label(if has_cover {
            "Replace cover"
        } else {
            "Choose cover"
        })
        .line_height(gpui::relative(LINE_HEIGHT))
        .debug_selector(|| "cover-art-area".into())
        .relative()
        .size(px(COVER_SIZE))
        .rounded(px(8.0))
        .overflow_hidden()
        .border_2()
        .border_dashed()
        .border_color(color(theme.border_secondary))
        .bg(color(theme.bg_drag_area))
        .cursor_pointer()
        .hover(move |style| style.border_color(accent).bg(hover_bg))
        .drag_over::<ExternalPaths>(move |style, _, _, _| style.border_color(accent).bg(hover_bg))
        .on_drop(cx.listener(move |panel, paths: &ExternalPaths, _, cx| {
            let Some(paths) = paths
                .paths()
                .iter()
                .map(|path| panel.link.path_text(path, cx))
                .collect()
            else {
                return;
            };
            panel.dispatch(
                SessionIntent::EditCover {
                    binding,
                    edit: CoverEdit::Drop(paths),
                },
                cx,
            );
        }))
        .child(content)
        .children(clear);
    action_button(
        area,
        !loading,
        cx.listener(move |panel, _, _, cx| panel.pick_cover(cx)),
    )
}

pub(super) fn render(
    panel: &MetadataPanel,
    metadata: &MetadataSnapshot,
    theme: &Theme,
    cx: &mut gpui::Context<MetadataPanel>,
) -> impl IntoElement {
    let binding = metadata.binding;
    let loading = metadata.cover.loading;
    let area = cover_box(panel, metadata, theme, cx);
    div()
        .w_full()
        .flex()
        .flex_col()
        .items_center()
        .gap(px(6.0))
        .child(field_label("Cover Art", theme))
        .child(area)
        .child(
            div()
                .w_full()
                .flex()
                .flex_row()
                .items_center()
                .gap(px(6.0))
                .child(
                    div()
                        .flex_1()
                        .min_w(px(0.0))
                        .child(panel.cover_url.render(theme)),
                )
                .child(action_button(
                    compact(button("cover-load-url", "Load", Tone::Secondary, theme))
                        .accessibility_label("Load cover from URL"),
                    !loading,
                    cx.listener(move |panel, _, _, cx| {
                        let url = panel.cover_url.value(cx).to_string();
                        panel.dispatch(
                            SessionIntent::EditCover {
                                binding,
                                edit: CoverEdit::Url(url),
                            },
                            cx,
                        );
                    }),
                )),
        )
        .child(action_button(
            compact(button("cover-paste", "Paste URL", Tone::Ghost, theme))
                .accessibility_label("Paste cover URL"),
            !loading,
            cx.listener(move |panel, _, _, cx| panel.paste_cover(cx)),
        ))
        .children(
            metadata
                .cover
                .notice
                .as_ref()
                .map(|notice| muted(cover_notice(notice), theme).text_center()),
        )
}

const COVER_SIZE: f32 = 180.0;

impl MetadataPanel {
    pub(super) fn dispatch(&self, intent: SessionIntent, cx: &mut App) {
        self.link.dispatch_session(intent, cx).detach();
    }

    pub(super) fn pick_cover(&mut self, cx: &mut gpui::Context<Self>) {
        let binding = self.displayed_binding.get();
        let picked = cx.prompt_for_paths(PathPromptOptions {
            files: true,
            directories: false,
            multiple: false,
            prompt: Some("Load Cover Image".into()),
        });
        cx.spawn(async move |panel, cx| match picked.await {
            Ok(Ok(Some(paths))) => {
                if let Some(path) = paths.into_iter().next() {
                    if let Err(error) = panel.update(cx, |panel, cx| {
                        let Some(path) = panel.link.path_text(&path, cx) else {
                            return;
                        };
                        panel.dispatch(
                            SessionIntent::EditCover {
                                binding,
                                edit: CoverEdit::File(path),
                            },
                            cx,
                        )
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
        if let Some(text) = text {
            self.dispatch(
                SessionIntent::EditCover {
                    binding: self.displayed_binding.get(),
                    edit: CoverEdit::Paste(text),
                },
                cx,
            );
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
