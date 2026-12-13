use std::path::Path;

use abb_engine::output_artifact::NamingPreset;
use abb_engine::session::{OutputPreview, OutputSnapshot, SessionIntent};
use gpui::{
    anchored, deferred, div, prelude::*, px, AnyElement, Context, IntoElement, PathPromptOptions,
    Render, SharedString, Subscription, Window,
};

use super::{encoder, tags};
use crate::link::SessionLink;
use crate::theme::{color, Theme};
use crate::ui::dropdown::{menu_toggle, Dropdown, MenuToggle};
use crate::ui::text_field::TextField;
use crate::ui::{
    action_button, button, checkbox_row, compact, field_label, inset, muted, panel,
    selectable_text, Tone, LABEL_TEXT,
};

pub struct OutputAndTagsPanel {
    pub(super) link: SessionLink,
    pub(super) open_menu: Option<SharedString>,
    template_field: TextField,
    claiming_preview: Option<String>,
    pub(super) show_all_tags: bool,
    pub(super) encoder_open: bool,
    _subscriptions: Vec<Subscription>,
}

impl OutputAndTagsPanel {
    pub fn new(link: SessionLink, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let link_edit = link.clone();
        let template_field = TextField::new(
            "{author}/{title}",
            move |value, _, cx| {
                link_edit
                    .dispatch_session(
                        SessionIntent::SetNamingTemplate {
                            template: value.to_string(),
                        },
                        cx,
                    )
                    .detach();
            },
            window,
            cx,
        );
        let parts = &link.parts;
        let subscriptions = vec![
            cx.observe_in(&parts.output, window, |view, output, _, cx| {
                let snapshot = output.read(cx).value.clone();
                view.open_ready_preview(&snapshot, cx);
                cx.notify();
            }),
            cx.observe(&parts.audio, |_, _, cx| cx.notify()),
            cx.observe(&parts.metadata, |_, _, cx| cx.notify()),
            cx.observe(&parts.titles, |_, _, cx| cx.notify()),
            cx.observe_window_appearance(window, |_, _, cx| cx.notify()),
        ];
        Self {
            link,
            open_menu: None,
            template_field,
            claiming_preview: None,
            show_all_tags: false,
            encoder_open: false,
            _subscriptions: subscriptions,
        }
    }

    pub(super) fn dispatch(&self, intent: SessionIntent, cx: &mut Context<Self>) {
        self.link.dispatch_session(intent, cx).detach();
    }

    pub(super) fn is_menu_open(&self, id: &str) -> bool {
        self.open_menu.as_deref() == Some(id)
    }

    pub(super) fn menu_toggle(
        &self,
        id: impl Into<SharedString>,
        cx: &Context<Self>,
    ) -> MenuToggle {
        menu_toggle(id, |view: &mut Self| &mut view.open_menu, cx)
    }

    #[cfg(test)]
    pub fn template_field(&self) -> &TextField {
        &self.template_field
    }

    fn open_ready_preview(&mut self, output: &OutputSnapshot, cx: &mut Context<Self>) {
        let Some(preview) = output.preview_run.as_ref().filter(|run| run.open_ready) else {
            return;
        };
        let run_id = preview.operation.operation_id.as_str().to_string();
        if self.claiming_preview.as_deref() == Some(run_id.as_str()) {
            return;
        }
        self.claiming_preview = Some(run_id.clone());
        let link = self.link.clone();
        let taken = link.take_preview_output(run_id, cx);
        cx.spawn(async move |_, cx| {
            let Some(path) = taken.await else {
                return;
            };
            if let Err(error) = crate::platform::open_path(Path::new(&path)) {
                let message = format!("Preview could not be opened: {error}");
                cx.update(|cx| link.refuse(message, cx));
            }
        })
        .detach();
    }

    fn pick_output_directory(&mut self, cx: &mut Context<Self>) {
        let picked = cx.prompt_for_paths(PathPromptOptions {
            files: false,
            directories: true,
            multiple: false,
            prompt: Some("Choose Output Folder".into()),
        });
        let link = self.link.clone();
        cx.spawn(async move |_, cx| {
            let directory = match picked.await {
                Ok(Ok(Some(paths))) => paths.into_iter().next(),
                Ok(Ok(None)) | Err(_) => None,
                Ok(Err(error)) => {
                    let message = format!("The folder picker did not open: {error}");
                    cx.update(|cx| link.refuse(message, cx));
                    None
                }
            };
            let Some(directory) = directory else {
                return;
            };
            let directory = directory.to_string_lossy().into_owned();
            cx.update(|cx| {
                link.dispatch_session(SessionIntent::SetOutputDirectory { directory }, cx)
                    .detach();
            });
        })
        .detach();
    }
}

fn folder_row(
    output: &OutputSnapshot,
    theme: &Theme,
    cx: &Context<OutputAndTagsPanel>,
) -> AnyElement {
    let chosen = output.directory.is_some();
    let folder = output
        .directory
        .clone()
        .unwrap_or_else(|| "No output folder chosen".into());
    let reveal = output.directory.clone().map(|path| {
        action_button(
            compact(button("reveal-output", "Reveal", Tone::Secondary, theme)),
            true,
            cx.listener(move |view, _, _, cx| {
                if let Err(error) = crate::platform::reveal_path(Path::new(&path)) {
                    view.link.refuse(error, cx);
                }
            }),
        )
    });
    div()
        .flex()
        .flex_row()
        .items_center()
        .gap(px(8.0))
        .pl(px(10.0))
        .pr(px(4.0))
        .py(px(4.0))
        .rounded(px(8.0))
        .bg(color(theme.bg_input))
        .child(
            div()
                .flex_1()
                .min_w(px(0.0))
                .overflow_hidden()
                .whitespace_nowrap()
                .text_ellipsis()
                .child(selectable_text(
                    "output-folder-path",
                    folder,
                    if chosen {
                        theme.text_primary
                    } else {
                        theme.text_muted
                    },
                )),
        )
        .children(reveal)
        .child(action_button(
            button("choose-output", "Browse...", Tone::Primary, theme)
                .debug_selector(|| "choose-output".into()),
            true,
            cx.listener(|view, _, _, cx| view.pick_output_directory(cx)),
        ))
        .into_any_element()
}

const NAMING_INFO_MENU: &str = "naming-preset-info";

fn naming_preset_info(
    view: &OutputAndTagsPanel,
    theme: &Theme,
    cx: &Context<OutputAndTagsPanel>,
) -> AnyElement {
    let open = view.is_menu_open(NAMING_INFO_MENU);
    let toggle = view.menu_toggle(NAMING_INFO_MENU, cx);
    let close = view.menu_toggle(NAMING_INFO_MENU, cx);
    let popover = open.then(|| {
        deferred(
            anchored().child(
                div()
                    .id("naming-preset-info-popover")
                    .debug_selector(|| "naming-preset-info-popover".into())
                    .occlude()
                    .mt(px(4.0))
                    .w(px(260.0))
                    .p(px(10.0))
                    .rounded(px(8.0))
                    .border_1()
                    .border_color(color(theme.border_secondary))
                    .bg(color(theme.bg_panel))
                    .text_color(color(theme.text_secondary))
                    .text_xs()
                    .shadow_md()
                    .on_mouse_down_out(move |_, window, cx| close(false, window, cx))
                    .child(
                        "ABS Default keeps Audiobookshelf-compatible paths. Custom Template \
                         stores your draft template.",
                    ),
            ),
        )
        .with_priority(1)
    });
    div()
        .relative()
        .flex_none()
        .child(
            div()
                .id(NAMING_INFO_MENU)
                .debug_selector(|| NAMING_INFO_MENU.into())
                .size(px(20.0))
                .flex()
                .items_center()
                .justify_center()
                .rounded_full()
                .border_1()
                .border_color(color(theme.border_secondary))
                .text_xs()
                .text_color(color(theme.text_muted))
                .cursor_pointer()
                .hover(|style| {
                    style
                        .border_color(color(theme.accent))
                        .text_color(color(theme.text_primary))
                })
                .on_click(move |_, window, cx| toggle(!open, window, cx))
                .child("i"),
        )
        .children(popover)
        .into_any_element()
}

fn naming_section(
    view: &OutputAndTagsPanel,
    output: &OutputSnapshot,
    theme: &Theme,
    cx: &Context<OutputAndTagsPanel>,
) -> AnyElement {
    let preset_id = "output-naming-preset";
    let options: Vec<SharedString> = vec!["ABS Default".into(), "Custom Template".into()];
    let selected = usize::from(output.preset == NamingPreset::CustomTemplate);
    let choose = cx.listener(|view, index: &usize, _, cx| {
        let preset = if *index == 0 {
            NamingPreset::AbsDefault
        } else {
            NamingPreset::CustomTemplate
        };
        view.dispatch(SessionIntent::SetNamingPreset { preset }, cx);
    });
    let toggle_year = cx.listener(|view, value: &bool, _, cx| {
        view.dispatch(
            SessionIntent::SetIncludeYear {
                include_year: *value,
            },
            cx,
        );
    });
    let preset = Dropdown::new(preset_id, "Naming preset", options, theme)
        .selected(Some(selected))
        .open(view.is_menu_open(preset_id))
        .on_toggle(view.menu_toggle(preset_id, cx))
        .on_choose(move |index, window, cx| choose(&index, window, cx));
    div()
        .flex()
        .flex_col()
        .gap(px(6.0))
        .child(
            div()
                .flex()
                .flex_row()
                .items_center()
                .gap(px(8.0))
                .child(div().w(px(96.0)).child(field_label("Naming preset", theme)))
                .child(preset)
                .child(naming_preset_info(view, theme, cx)),
        )
        .children((output.preset == NamingPreset::AbsDefault).then(|| {
            checkbox_row(
                "include-year",
                "Include year segment (YYYY)",
                output.include_year,
                theme,
                move |value, window, cx| toggle_year(&value, window, cx),
            )
        }))
        .children((output.preset == NamingPreset::CustomTemplate).then(|| {
            div()
                .debug_selector(|| "custom-template-row".into())
                .flex()
                .flex_col()
                .gap(px(4.0))
                .child(view.template_field.render(theme))
                .children(
                    output
                        .template
                        .trim()
                        .is_empty()
                        .then(|| muted("Enter a naming template.", theme)),
                )
        }))
        .child(
            div()
                .flex()
                .flex_row()
                .gap(px(6.0))
                .child(field_label("Example:", theme))
                .child(
                    div()
                        .flex_1()
                        .min_w(px(0.0))
                        .text_size(px(LABEL_TEXT))
                        .child(selectable_text(
                            "output-preview-path",
                            output_preview_text(&output.preview),
                            theme.text_muted,
                        )),
                ),
        )
        .into_any_element()
}

fn output_preview_text(preview: &OutputPreview) -> String {
    match preview {
        OutputPreview::NoDirectory => "Choose an output folder to preview the path.".into(),
        OutputPreview::NoTitle => "Import a title to preview the path.".into(),
        OutputPreview::Path { path } => path.clone(),
        OutputPreview::Unavailable { message } => message.clone(),
    }
}

impl Render for OutputAndTagsPanel {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = Theme::for_appearance(window.appearance());
        let output = self.link.parts.output.read(cx).value.clone();
        let audio = self.link.parts.audio.read(cx).value.clone();
        let metadata = self.link.parts.metadata.read(cx).value.clone();
        let has_titles = !self.link.parts.titles.read(cx).value.titles.is_empty();
        self.template_field.sync(&output.template, window, cx);
        panel(theme)
            .debug_selector(|| "output-section".into())
            .child(
                div()
                    .flex()
                    .flex_row()
                    .items_start()
                    .gap(px(10.0))
                    .child(
                        inset(theme)
                            .flex_grow(1.15)
                            .flex_basis(px(0.0))
                            .min_w(px(0.0))
                            .gap(px(8.0))
                            .child(folder_row(&output, theme, cx))
                            .child(naming_section(self, &output, theme, cx))
                            .child(encoder::render(self, &audio, theme, cx)),
                    )
                    .child(
                        inset(theme)
                            .flex_grow(1.0)
                            .flex_basis(px(0.0))
                            .min_w(px(0.0))
                            .child(tags::render(
                                self,
                                &metadata.tags,
                                &output,
                                has_titles,
                                theme,
                                cx,
                            )),
                    ),
            )
    }
}
