use std::path::PathBuf;

use abb_engine::app_settings::AcquisitionLane;
use abb_engine::audio::supported_audio_import_support_text;
use abb_engine::session::SessionIntent;
use gpui::{
    div, prelude::*, px, AnyElement, Context, ExternalPaths, IntoElement, PathPromptOptions,
};

use super::text::notice_text;
use super::{Scene, WorkspaceView};
use crate::theme::{color, Theme};
use crate::ui::split_button::{SplitButton, SplitOption, SplitTone};
use crate::ui::{action_button, button, focus_ring, said, Ring, Tone, BODY_TEXT, LINE_HEIGHT};
use gpui_base::Button;

const ADD_MENU: &str = "add-local";
const IMPORT_MENU: &str = "import-lanes";

const ADD_OPTIONS: [(PickKind, &str, &str); 2] = [
    (PickKind::Folder, "Add Folder", "add-folder"),
    (PickKind::Files, "Add Files", "add-files"),
];

const IMPORT_LANES: [(AcquisitionLane, &str, &str); 2] = [
    (AcquisitionLane::Audible, "Audible", "import-lane-audible"),
    (AcquisitionLane::Indexer, "Indexer", "import-lane-indexer"),
];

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
        let Some(paths) = paths
            .iter()
            .map(|path| self.link.path_text(path, cx))
            .collect()
        else {
            return;
        };
        self.dispatch(SessionIntent::Import { paths }, cx);
    }

    pub fn pick_imports(&mut self, kind: PickKind, cx: &mut Context<Self>) {
        let (files, prompt) = match kind {
            PickKind::Files => (true, "Add Audio Files"),
            PickKind::Folder => (false, "Add Folder"),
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

fn add_local_split(
    view: &WorkspaceView,
    unlocked: bool,
    theme: &Theme,
    cx: &Context<WorkspaceView>,
) -> AnyElement {
    let options = ADD_OPTIONS
        .into_iter()
        .map(|(kind, label, selector)| SplitOption {
            label,
            selector,
            on_pick: {
                let pick = cx.listener(move |view, _: &(), _, cx| {
                    view.close_menus(cx);
                    view.pick_imports(kind, cx);
                });
                Box::new(move |window, cx| pick(&(), window, cx))
            },
        })
        .collect();
    let toggle = view.menu_toggle(ADD_MENU, cx);
    SplitButton {
        main_id: "add-local",
        caret_id: "add-split-caret",
        dropdown_id: "add-split-dropdown",
        label: "Add",
        tone: SplitTone::Secondary,
        enabled: unlocked,
        open: view.is_menu_open(ADD_MENU),
        on_main: Box::new(cx.listener(|view, _, _, cx| {
            view.close_menus(cx);
            view.pick_imports(PickKind::Folder, cx);
        })),
        on_toggle: Box::new(move |open, window, cx| toggle(open, window, cx)),
        options,
        theme: *theme,
    }
    .into_any_element()
}

pub fn remote_source_acquire(
    view: &WorkspaceView,
    scene: &Scene,
    theme: &Theme,
    cx: &Context<WorkspaceView>,
) -> AnyElement {
    let unlocked = !scene.titles.order_locked;
    let options = IMPORT_LANES
        .into_iter()
        .map(|(lane, label, selector)| SplitOption {
            label,
            selector,
            on_pick: {
                let pick = cx.listener(move |view, _: &(), window, cx| {
                    view.close_menus(cx);
                    view.open_remote_source(Some(lane), window, cx);
                });
                Box::new(move |window, cx| pick(&(), window, cx))
            },
        })
        .collect();
    let toggle = view.menu_toggle(IMPORT_MENU, cx);
    SplitButton {
        main_id: "open-remote-source",
        caret_id: "import-split-caret",
        dropdown_id: "import-split-dropdown",
        label: "Import",
        tone: SplitTone::Primary,
        enabled: unlocked,
        open: view.is_menu_open(IMPORT_MENU),
        on_main: Box::new(cx.listener(|view, _, window, cx| {
            view.close_menus(cx);
            view.open_remote_source(None, window, cx);
        })),
        on_toggle: Box::new(move |open, window, cx| toggle(open, window, cx)),
        options,
        theme: *theme,
    }
    .into_any_element()
}

pub fn actions(
    view: &WorkspaceView,
    scene: &Scene,
    theme: &Theme,
    cx: &Context<WorkspaceView>,
) -> impl IntoElement {
    let unlocked = !scene.titles.order_locked;
    let clear = (!scene.titles.titles.is_empty()).then(|| {
        action_button(
            button("clear-all", "Clear", Tone::Danger, theme)
                .accessibility_label("Clear all titles")
                .debug_selector(|| "clear-all".into()),
            unlocked,
            cx.listener(|view, _, _, cx| view.dispatch(SessionIntent::ClearAll, cx)),
        )
    });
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
        .child(add_local_split(view, unlocked, theme, cx))
        .child(remote_source_acquire(view, scene, theme, cx))
        .children(clear)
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
                    .map(|line| div().child(said(line.to_string())))
                    .collect::<Vec<_>>(),
            )
            .into_any_element(),
    )
}

pub fn drop_zone(scene: &Scene, theme: &Theme, cx: &Context<WorkspaceView>) -> impl IntoElement {
    let empty = scene.titles.titles.is_empty();
    let accent = color(theme.accent);
    let hover_bg = color(theme.bg_hover);
    let zone = focus_ring(Button::new("drop-zone"), Ring::Inside, theme)
        .accessibility_id("drop-zone")
        .accessibility_label("Choose audio files")
        .line_height(gpui::relative(LINE_HEIGHT))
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
        .border_color(color(theme.border_secondary))
        .bg(color(theme.bg_drag_area))
        .text_size(px(BODY_TEXT))
        .text_center()
        .text_color(color(theme.text_secondary))
        .hover(move |style| style.border_color(accent).bg(hover_bg))
        .drag_over::<ExternalPaths>(move |style, _, _, _| style.border_color(accent).bg(hover_bg))
        .child(said(
            "Drop files or folders here, click to choose files, or use Add Folder",
        ))
        .child(
            div()
                .text_xs()
                .text_color(color(theme.text_muted))
                .child(said(supported_audio_import_support_text())),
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
