mod audio;
mod collision_dialog;
mod default_audio;
mod drag;
mod file_list;
mod import;
mod inspector;
mod left_column;
mod list_nav;
mod lookup;
mod metadata;
mod notices;
mod output;
mod remote_source;
mod selection_audio;
mod settings_dialog;
mod status;
mod text;
mod title_extras;

use std::collections::HashSet;

use abb_engine::app_settings::{AcquisitionLane, SettingsIntent, SettingsSnapshot};
use abb_engine::session::{
    AudioSnapshot, OutputSnapshot, SelectionModifiers, SelectionSnapshot, SessionIntent,
    TitlesSnapshot,
};
use abb_engine::work_runtime::WorkOperationsSnapshot;
use gpui::{
    div, prelude::*, px, App, ClickEvent, Context, Entity, FocusHandle, IntoElement, ListAlignment,
    ListState, Render, SharedString, Subscription, Window,
};

use crate::link::SessionLink;
use crate::shell::{OpenSettings, SaveMetadata, SelectAllTitles};
use crate::store::NoticeStore;
use crate::theme::{color, Theme};
use crate::ui::cover_cache::CoverCache;

pub use inspector::{inspector_view, InspectorContext, InspectorView};
pub use text::{
    audio_properties, format_bitrate, format_duration, format_file_size, notice_text,
    recovery_text, submission_text, title_details,
};

type MenuToggle = Box<dyn Fn(bool, &mut Window, &mut App)>;
type SelectAllHandler = Box<dyn Fn(&SelectAllTitles, &mut Window, &mut App)>;

pub const FILE_LIST_CONTEXT: &str = "FileList";
pub const IMPORT_FILES_PROMPT: &str = "Add Audio Files";
pub const IMPORT_FOLDER_PROMPT: &str = "Add Folder";
pub const OUTPUT_PROMPT: &str = "Choose Output Folder";

pub(crate) struct Scene {
    pub titles: TitlesSnapshot,
    pub selection: SelectionSnapshot,
    pub audio: AudioSnapshot,
    pub output: OutputSnapshot,
    pub settings: SettingsSnapshot,
    pub work: WorkOperationsSnapshot,
    pub notices: NoticeStore,
}

impl Scene {
    fn read(link: &SessionLink, cx: &App) -> Self {
        let parts = &link.parts;
        Self {
            titles: parts.titles.read(cx).value.clone(),
            selection: parts.selection.read(cx).value.clone(),
            audio: parts.audio.read(cx).value.clone(),
            output: parts.output.read(cx).value.clone(),
            settings: link.settings.read(cx).value.clone(),
            work: link.work.read(cx).value.clone(),
            notices: link.notices.read(cx).clone(),
        }
    }

    pub fn selected_ids(&self) -> Vec<String> {
        self.selection
            .selected_indices
            .iter()
            .filter_map(|index| self.titles.titles.get(*index))
            .map(|title| title.anchor.input_id.clone())
            .collect()
    }
}

pub fn click_modifiers(event: &ClickEvent) -> SelectionModifiers {
    let modifiers = event.modifiers();
    SelectionModifiers {
        multi: modifiers.platform || modifiers.control,
        range: modifiers.shift,
    }
}

pub struct WorkspaceView {
    link: SessionLink,
    covers: Entity<CoverCache>,
    metadata_panel: Entity<metadata::MetadataPanel>,
    output_panel: Entity<output::OutputAndTagsPanel>,
    status_panel: Entity<status::StatusAndWorkPanel>,
    lookup_modal: Entity<lookup::MetadataLookupModal>,
    settings_modal: Entity<settings_dialog::AppSettingsModal>,
    remote_modal: Entity<remote_source::RemoteSourceModal>,
    focus: FocusHandle,
    list_focus: FocusHandle,
    file_list_state: ListState,
    dialog_focus: FocusHandle,
    dialog_open: bool,
    settings_open: bool,
    open_menu: Option<SharedString>,
    expanded: HashSet<String>,
    audio_panel: Option<String>,
    selection_audio_open: bool,
    _subscriptions: Vec<Subscription>,
}

impl WorkspaceView {
    pub fn new(link: SessionLink, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let covers = cx.new(|_| CoverCache::new(link.clone()));
        let metadata_panel =
            cx.new(|cx| metadata::MetadataPanel::new(link.clone(), covers.clone(), window, cx));
        let output_panel = cx.new(|cx| output::OutputAndTagsPanel::new(link.clone(), window, cx));
        let status_panel =
            cx.new(|cx| status::StatusAndWorkPanel::new(link.clone(), covers.clone(), window, cx));
        let lookup_modal =
            cx.new(|cx| lookup::MetadataLookupModal::new(link.clone(), covers.clone(), window, cx));
        let weak_close = cx.entity().downgrade();
        let settings_modal = cx.new(|cx| {
            settings_dialog::AppSettingsModal::new(
                link.clone(),
                move |window, cx| {
                    if let Err(error) = weak_close.update(cx, |view, cx| {
                        view.set_settings_open(false, window, cx);
                    }) {
                        log::debug!("Workspace closed before settings modal dismissed: {error}");
                    }
                },
                window,
                cx,
            )
        });
        let weak_open = cx.entity().downgrade();
        let remote_modal = cx.new(|cx| {
            remote_source::RemoteSourceModal::new(
                link.clone(),
                covers.clone(),
                move |window, cx| {
                    if let Err(error) = weak_open.update(cx, |view, cx| {
                        view.set_settings_open(true, window, cx);
                    }) {
                        log::debug!(
                            "Workspace closed before remote source opened settings: {error}"
                        );
                    }
                },
                window,
                cx,
            )
        });
        let parts = &link.parts;
        let mut subscriptions = vec![
            cx.observe(&parts.titles, |_, _, cx| cx.notify()),
            cx.observe(&parts.selection, |_, _, cx| cx.notify()),
            cx.observe(&parts.metadata, |_, _, cx| cx.notify()),
            cx.observe(&parts.audio, |_, _, cx| cx.notify()),
            cx.observe(&link.work, |_, _, cx| cx.notify()),
            cx.observe(&link.settings, |_, _, cx| cx.notify()),
            cx.observe(&link.notices, |_, _, cx| cx.notify()),
            cx.observe(&covers, |_, _, cx| cx.notify()),
            cx.observe_window_appearance(window, |_, _, cx| {
                gpui_base::apply_system_reduce_motion(cx);
                cx.notify();
            }),
        ];
        subscriptions.push(
            cx.observe_in(&parts.output, window, |view, output, window, cx| {
                let open = output.read(cx).value.collision_review.is_some();
                if open && !view.dialog_open {
                    view.dialog_focus.focus(window, cx);
                } else if !open && view.dialog_open {
                    view.focus.focus(window, cx);
                }
                view.dialog_open = open;
                view.open_menu = None;
                cx.notify();
            }),
        );
        let focus = cx.focus_handle();
        focus.focus(window, cx);
        Self {
            link,
            covers,
            metadata_panel,
            output_panel,
            status_panel,
            lookup_modal,
            settings_modal,
            remote_modal,
            focus,
            list_focus: cx.focus_handle(),
            file_list_state: ListState::new(0, ListAlignment::Top, px(200.0)),
            dialog_focus: cx.focus_handle(),
            dialog_open: false,
            settings_open: false,
            open_menu: None,
            expanded: HashSet::new(),
            audio_panel: None,
            selection_audio_open: false,
            _subscriptions: subscriptions,
        }
    }

    pub fn link(&self) -> &SessionLink {
        &self.link
    }

    pub fn covers(&self) -> &Entity<CoverCache> {
        &self.covers
    }

    pub fn settings_open(&self) -> bool {
        self.settings_open
    }

    pub fn dispatch(&self, intent: SessionIntent, cx: &mut App) {
        self.link.dispatch_session(intent, cx).detach();
    }

    pub fn dispatch_settings(&self, intent: SettingsIntent, cx: &mut App) {
        self.link.dispatch_settings(intent, cx).detach();
    }

    pub fn save(&mut self, cx: &mut Context<Self>) {
        self.dispatch(SessionIntent::Save, cx);
    }

    pub fn set_settings_open(&mut self, open: bool, window: &mut Window, cx: &mut Context<Self>) {
        self.settings_open = open;
        self.settings_modal
            .update(cx, |modal, cx| modal.set_open(open, window, cx));
        if !open {
            self.focus.focus(window, cx);
        }
        cx.notify();
    }

    pub fn toggle_settings(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.set_settings_open(!self.settings_open, window, cx);
    }

    pub fn open_remote_source(
        &mut self,
        lane: Option<AcquisitionLane>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.remote_modal
            .update(cx, |modal, cx| modal.open(lane, window, cx));
        cx.notify();
    }

    pub fn select_all(&mut self, cx: &mut Context<Self>) {
        self.dispatch(SessionIntent::SelectAll, cx);
    }

    pub fn select_title(
        &mut self,
        index: usize,
        modifiers: SelectionModifiers,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(title_id) = self
            .link
            .parts
            .titles
            .read(cx)
            .value
            .titles
            .get(index)
            .map(|title| title.anchor.input_id.clone())
        else {
            return;
        };
        self.list_focus.focus(window, cx);
        self.dispatch(
            SessionIntent::SelectFile {
                title_id,
                modifiers,
            },
            cx,
        );
    }

    pub fn is_menu_open(&self, id: &str) -> bool {
        self.open_menu.as_deref() == Some(id)
    }

    pub fn set_menu(&mut self, id: SharedString, open: bool, cx: &mut Context<Self>) {
        if open {
            self.open_menu = Some(id);
        } else if self.open_menu.as_ref() == Some(&id) {
            self.open_menu = None;
        }
        cx.notify();
    }

    fn menu_toggle(&self, id: impl Into<SharedString>, cx: &Context<Self>) -> MenuToggle {
        let id = id.into();
        let listener = cx.listener(move |view: &mut Self, open: &bool, _, cx| {
            view.set_menu(id.clone(), *open, cx);
        });
        Box::new(move |open, window, cx| listener(&open, window, cx))
    }

    pub fn toggle_expanded(&mut self, title_id: &str, cx: &mut Context<Self>) {
        if !self.expanded.remove(title_id) {
            self.expanded.insert(title_id.to_string());
        }
        cx.notify();
    }

    pub fn toggle_audio_panel(&mut self, title_id: &str, cx: &mut Context<Self>) {
        self.open_menu = None;
        self.audio_panel = match self.audio_panel.take() {
            Some(open) if open == title_id => None,
            Some(_) | None => Some(title_id.to_string()),
        };
        cx.notify();
    }

    pub fn toggle_selection_audio(&mut self, cx: &mut Context<Self>) {
        self.open_menu = None;
        self.selection_audio_open = !self.selection_audio_open;
        cx.notify();
    }

    fn right_column(
        &self,
        scene: &Scene,
        theme: &Theme,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        div()
            .id("right-column")
            .flex_1()
            .min_w(px(360.0))
            .h_full()
            .flex()
            .flex_col()
            .gap(px(10.0))
            .children(notices::settings_notice(self, scene, theme, cx))
            .children(notices::refusal(scene, theme, cx))
            .children(notices::quit_reminder(scene, theme))
            .child(
                div()
                    .id("right-column-scroll")
                    .flex_1()
                    .min_h(px(0.0))
                    .overflow_y_scroll()
                    .flex()
                    .flex_col()
                    .gap(px(10.0))
                    .child(self.metadata_panel.clone())
                    .child(self.output_panel.clone()),
            )
            .child(div().flex_none().child(self.status_panel.clone()))
    }
}

impl Render for WorkspaceView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = Theme::for_appearance(window.appearance());
        let scene = Scene::read(&self.link, cx);
        let title_count = scene.titles.titles.len();
        if self.file_list_state.item_count() != title_count {
            self.file_list_state.reset(title_count);
        }
        let dialog = collision_dialog::render(self, &scene, theme, cx);
        div()
            .id("workspace")
            .key_context("Workspace")
            .track_focus(&self.focus)
            .on_action(cx.listener(|view, _: &SaveMetadata, _, cx| view.save(cx)))
            .on_action(cx.listener(|view, _: &OpenSettings, window, cx| {
                view.toggle_settings(window, cx);
            }))
            .relative()
            .size_full()
            .flex()
            .bg(color(theme.bg_main))
            .text_color(color(theme.text_primary))
            .child(
                div()
                    .size_full()
                    .flex()
                    .flex_row()
                    .gap(px(12.0))
                    .p(px(12.0))
                    .child(left_column::render(self, &scene, theme, cx))
                    .child(self.right_column(&scene, theme, cx)),
            )
            .children(dialog)
            .child(self.lookup_modal.clone())
            .child(self.settings_modal.clone())
            .child(self.remote_modal.clone())
            .child(gpui_base::TextSelectionLayer)
    }
}

pub(crate) fn select_all_listener(cx: &Context<WorkspaceView>) -> SelectAllHandler {
    Box::new(cx.listener(|view, _: &SelectAllTitles, _, cx| view.select_all(cx)))
}

#[cfg(test)]
#[path = "workspace_tests.rs"]
mod tests;
