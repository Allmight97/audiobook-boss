use std::path::PathBuf;

use abb_engine::app_settings::AcquisitionLane;
use abb_engine::audio::supported_audio_import_support_text;
use abb_engine::session::SessionIntent;
use gpui::{
    anchored, deferred, div, prelude::*, px, AnyElement, App, ClickEvent, Context, ExternalPaths,
    FontWeight, IntoElement, PathPromptOptions, SharedString, Window,
};

use super::text::notice_text;
use super::{Scene, WorkspaceView};
use crate::theme::{color, Theme};
use crate::ui::{
    action_button, button, primary_gradient, primary_hover_gradient, Tone, BODY_TEXT, BUTTON_TEXT,
};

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
        let paths = paths
            .iter()
            .map(|path| path.to_string_lossy().into_owned())
            .collect();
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

type ClickAction = Box<dyn Fn(&ClickEvent, &mut Window, &mut App)>;

struct SplitOption {
    label: &'static str,
    selector: &'static str,
    on_click: ClickAction,
}

struct SplitButton {
    menu_key: &'static str,
    main_id: &'static str,
    caret_id: &'static str,
    dropdown_id: &'static str,
    label: &'static str,
    tone: Tone,
    unlocked: bool,
    on_main: ClickAction,
    options: Vec<SplitOption>,
}

fn split_menu(
    view: &WorkspaceView,
    menu_key: &'static str,
    dropdown_id: &'static str,
    options: Vec<SplitOption>,
    theme: &Theme,
    cx: &Context<WorkspaceView>,
) -> AnyElement {
    let close = view.menu_toggle(menu_key, cx);
    let hover = color(theme.bg_hover);
    let rows = options.into_iter().map(|option| {
        let selector = option.selector;
        div()
            .id(selector)
            .debug_selector(move || selector.into())
            .px(px(12.0))
            .py(px(6.0))
            .text_size(px(BODY_TEXT))
            .whitespace_nowrap()
            .cursor_pointer()
            .hover(move |style| style.bg(hover))
            .on_click(option.on_click)
            .child(option.label)
    });
    deferred(
        anchored().child(
            div()
                .id(dropdown_id)
                .debug_selector(move || dropdown_id.into())
                .occlude()
                .mt(px(4.0))
                .min_w(px(136.0))
                .py(px(4.0))
                .rounded(px(8.0))
                .border_1()
                .border_color(color(theme.border_secondary))
                .bg(color(theme.bg_panel))
                .text_color(color(theme.text_primary))
                .shadow_md()
                .on_mouse_down_out(move |_, window, cx| close(false, window, cx))
                .children(rows),
        ),
    )
    .with_priority(1)
    .into_any_element()
}

struct SplitPalette {
    text: gpui::Rgba,
    hover_text: gpui::Rgba,
    border: gpui::Rgba,
    divider: gpui::Rgba,
    hover_bg: gpui::Background,
}

fn split_palette(tone: Tone, theme: &Theme) -> SplitPalette {
    match tone {
        Tone::Primary => SplitPalette {
            text: color(theme.text_inverse),
            hover_text: color(theme.text_inverse),
            border: color(theme.button_fill),
            divider: gpui::rgba(0xffffff40),
            hover_bg: primary_hover_gradient(theme),
        },
        Tone::Secondary => SplitPalette {
            text: color(theme.text_secondary),
            hover_text: color(theme.text_primary),
            border: color(theme.border_secondary),
            divider: if theme.bg_main == crate::theme::DARK.bg_main {
                gpui::rgba(0xffffff2c)
            } else {
                color(theme.border_secondary)
            },
            hover_bg: color(theme.button_secondary_hover).into(),
        },
        Tone::Danger | Tone::Ghost => SplitPalette {
            text: color(theme.text_secondary),
            hover_text: color(theme.text_primary),
            border: color(theme.border_secondary),
            divider: color(theme.border_secondary),
            hover_bg: color(theme.bg_hover).into(),
        },
    }
}

fn split_button(
    view: &WorkspaceView,
    spec: SplitButton,
    theme: &Theme,
    cx: &Context<WorkspaceView>,
) -> AnyElement {
    let menu_open = view.is_menu_open(spec.menu_key);
    let palette = split_palette(spec.tone, theme);
    let main_id = spec.main_id;
    let caret_id = spec.caret_id;
    let hover_bg = palette.hover_bg;
    let hover_text = palette.hover_text;
    let main = action_button(
        div()
            .id(main_id)
            .debug_selector(move || main_id.into())
            .flex_none()
            .flex()
            .items_center()
            .justify_center()
            .h_full()
            .rounded_l_full()
            .pl(px(14.0))
            .pr(px(10.0))
            .text_size(px(BUTTON_TEXT))
            .font_weight(FontWeight::SEMIBOLD)
            .whitespace_nowrap()
            .text_color(palette.text)
            .cursor_pointer()
            .hover(move |style| style.bg(hover_bg).text_color(hover_text))
            .child(spec.label),
        spec.unlocked,
        spec.on_main,
    );
    let toggle = view.menu_toggle(spec.menu_key, cx);
    let caret = action_button(
        div()
            .id(caret_id)
            .debug_selector(move || caret_id.into())
            .flex_none()
            .flex()
            .items_center()
            .justify_center()
            .h_full()
            .rounded_r_full()
            .pl(px(7.0))
            .pr(px(10.0))
            .text_size(px(11.0))
            .text_color(palette.text)
            .cursor_pointer()
            .hover(move |style| style.bg(hover_bg).text_color(hover_text))
            .child("▾"),
        spec.unlocked,
        move |_, window, cx| toggle(!menu_open, window, cx),
    );
    let mut pill = div()
        .flex_none()
        .flex()
        .flex_row()
        .items_center()
        .h(px(28.0))
        .rounded_full()
        .border_1()
        .border_color(palette.border)
        .child(main)
        .child(div().w(px(1.0)).h_full().bg(palette.divider))
        .child(caret);
    pill = match spec.tone {
        Tone::Primary => pill.bg(primary_gradient(theme)).shadow_sm(),
        Tone::Secondary | Tone::Danger | Tone::Ghost => pill.bg(color(theme.button_secondary)),
    };
    if !spec.unlocked {
        pill = pill.opacity(0.4).shadow_none();
    }
    div()
        .relative()
        .flex_none()
        .child(pill)
        .children((menu_open && spec.unlocked).then(|| {
            split_menu(
                view,
                spec.menu_key,
                spec.dropdown_id,
                spec.options,
                theme,
                cx,
            )
        }))
        .into_any_element()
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
            on_click: Box::new(cx.listener(move |view, _, _, cx| {
                view.close_menus(cx);
                view.pick_imports(kind, cx);
            })),
        })
        .collect();
    split_button(
        view,
        SplitButton {
            menu_key: ADD_MENU,
            main_id: "add-local",
            caret_id: "add-split-caret",
            dropdown_id: "add-split-dropdown",
            label: "Add",
            tone: Tone::Secondary,
            unlocked,
            on_main: Box::new(cx.listener(|view, _, _, cx| {
                view.close_menus(cx);
                view.pick_imports(PickKind::Folder, cx);
            })),
            options,
        },
        theme,
        cx,
    )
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
            on_click: Box::new(cx.listener(move |view, _, window, cx| {
                view.close_menus(cx);
                view.open_remote_source(Some(lane), window, cx);
            })),
        })
        .collect();
    split_button(
        view,
        SplitButton {
            menu_key: IMPORT_MENU,
            main_id: "open-remote-source",
            caret_id: "import-split-caret",
            dropdown_id: "import-split-dropdown",
            label: "Import",
            tone: Tone::Primary,
            unlocked,
            on_main: Box::new(cx.listener(|view, _, window, cx| {
                view.close_menus(cx);
                view.open_remote_source(None, window, cx);
            })),
            options,
        },
        theme,
        cx,
    )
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
            button("clear-all", "Clear", Tone::Danger, theme).debug_selector(|| "clear-all".into()),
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
                    .map(|line| div().child(SharedString::from(line.to_string())))
                    .collect::<Vec<_>>(),
            )
            .into_any_element(),
    )
}

pub fn drop_zone(scene: &Scene, theme: &Theme, cx: &Context<WorkspaceView>) -> impl IntoElement {
    let empty = scene.titles.titles.is_empty();
    let accent = color(theme.accent);
    let hover_bg = color(theme.bg_hover);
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
        .border_color(color(theme.border_secondary))
        .bg(color(theme.bg_drag_area))
        .text_size(px(BODY_TEXT))
        .text_center()
        .text_color(color(theme.text_secondary))
        .hover(move |style| style.border_color(accent).bg(hover_bg))
        .drag_over::<ExternalPaths>(move |style, _, _, _| style.border_color(accent).bg(hover_bg))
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
