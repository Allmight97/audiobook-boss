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
mod text;
mod title_extras;
mod work_card;

use std::collections::HashSet;
use std::rc::Rc;

use abb_engine::app_settings::{SettingsIntent, SettingsSnapshot};
use abb_engine::remote_source::ProviderId;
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
use crate::ui::base_text;
use crate::ui::cover_cache::CoverCache;
use crate::ui::dialog::ModalFocus;
use crate::ui::dropdown::{menu_toggle, MenuToggle};
use crate::ui::scroll::scroll_y;

type SelectAllHandler = Box<dyn Fn(&SelectAllTitles, &mut Window, &mut App)>;

pub const FILE_LIST_CONTEXT: &str = "FileList";

pub(crate) struct Scene {
    pub titles: Rc<TitlesSnapshot>,
    pub selection: Rc<SelectionSnapshot>,
    pub audio: Rc<AudioSnapshot>,
    pub output: Rc<OutputSnapshot>,
    pub settings: Rc<SettingsSnapshot>,
    pub work: Rc<WorkOperationsSnapshot>,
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
    work_card: Entity<work_card::WorkPanel>,
    lookup_modal: Entity<lookup::MetadataLookupModal>,
    settings_modal: Entity<settings_dialog::AppSettingsModal>,
    remote_modal: Entity<remote_source::RemoteSourceModal>,
    focus: FocusHandle,
    list_focus: FocusHandle,
    file_list_state: ListState,
    dialog_focus: FocusHandle,
    dialog: ModalFocus,
    open_menu: Option<SharedString>,
    expanded: HashSet<String>,
    audio_trigger: Option<FocusHandle>,
    audio_panel: Option<String>,
    selection_audio_open: bool,
    audio_advanced_open: bool,
    _subscriptions: Vec<Subscription>,
}

impl WorkspaceView {
    pub fn new(link: SessionLink, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let covers = cx.new(|_| CoverCache::new(link.clone()));
        let metadata_panel =
            cx.new(|cx| metadata::MetadataPanel::new(link.clone(), covers.clone(), window, cx));
        let output_panel = cx.new(|cx| output::OutputAndTagsPanel::new(link.clone(), window, cx));
        let work_card =
            cx.new(|cx| work_card::WorkPanel::new(link.clone(), covers.clone(), window, cx));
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
                let value = &output.read(cx).value;
                let open = value.collision_review.is_some() || value.restart_prompt.is_some();
                if open {
                    view.open_menu = None;
                    view.dialog.open(&view.dialog_focus, window, cx);
                } else {
                    view.dialog.close(window, cx);
                }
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
            work_card,
            lookup_modal,
            settings_modal,
            remote_modal,
            focus,
            list_focus: cx.focus_handle().tab_stop(true),
            file_list_state: ListState::new(0, ListAlignment::Top, px(200.0)),
            dialog_focus: cx.focus_handle(),
            dialog: ModalFocus::Closed,
            open_menu: None,
            expanded: HashSet::new(),
            audio_trigger: None,
            audio_panel: None,
            selection_audio_open: false,
            audio_advanced_open: false,
            _subscriptions: subscriptions,
        }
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
        self.settings_modal
            .update(cx, |modal, cx| modal.set_open(open, window, cx));
        cx.notify();
    }

    pub fn toggle_settings(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let open = self.settings_modal.read(cx).is_open();
        self.set_settings_open(!open, window, cx);
    }

    pub fn open_remote_source(
        &mut self,
        lane: Option<ProviderId>,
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

    fn menu_toggle(&self, id: impl Into<SharedString>, cx: &Context<Self>) -> MenuToggle {
        menu_toggle(id, |view: &mut Self| &mut view.open_menu, cx)
    }

    fn close_menus(&mut self, cx: &mut Context<Self>) {
        if self.open_menu.take().is_some() {
            cx.notify();
        }
    }

    pub fn toggle_expanded(&mut self, title_id: &str, cx: &mut Context<Self>) {
        if !self.expanded.remove(title_id) {
            self.expanded.insert(title_id.to_string());
        }
        cx.notify();
    }

    fn dismiss_audio(&mut self, window: &mut Window, cx: &mut Context<Self>) -> bool {
        if self.audio_panel.is_none() && !self.selection_audio_open {
            return false;
        }
        if self.open_menu.is_some() {
            self.close_menus(cx);
            return true;
        }
        self.close_audio_panel(cx);
        self.close_selection_audio(cx);
        if let Some(trigger) = self.audio_trigger.take() {
            trigger.focus(window, cx);
        }
        true
    }

    pub fn toggle_audio_panel(&mut self, title_id: &str, cx: &mut Context<Self>) {
        self.open_menu = None;
        self.selection_audio_open = false;
        self.audio_advanced_open = false;
        self.audio_panel = match self.audio_panel.take() {
            Some(open) if open == title_id => None,
            Some(_) | None => Some(title_id.to_string()),
        };
        cx.notify();
    }

    pub fn close_audio_panel(&mut self, cx: &mut Context<Self>) {
        if self.audio_panel.take().is_some() {
            self.open_menu = None;
            self.audio_advanced_open = false;
            cx.notify();
        }
    }

    pub fn toggle_audio_advanced(&mut self, cx: &mut Context<Self>) {
        self.open_menu = None;
        self.audio_advanced_open = !self.audio_advanced_open;
        cx.notify();
    }

    pub fn toggle_selection_audio(&mut self, cx: &mut Context<Self>) {
        self.open_menu = None;
        self.audio_panel = None;
        self.audio_advanced_open = false;
        self.selection_audio_open = !self.selection_audio_open;
        cx.notify();
    }

    pub fn close_selection_audio(&mut self, cx: &mut Context<Self>) {
        if self.selection_audio_open {
            self.open_menu = None;
            self.audio_advanced_open = false;
            self.selection_audio_open = false;
            cx.notify();
        }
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
            .child(scroll_y(
                "right-column-scroll",
                div()
                    .flex_1()
                    .min_h(px(0.0))
                    .flex()
                    .flex_col()
                    .gap(px(10.0))
                    .child(self.metadata_panel.clone())
                    .child(self.output_panel.clone()),
                theme,
            ))
            .child(div().flex_none().child(self.work_card.clone()))
    }
}

impl Render for WorkspaceView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = Theme::for_appearance(window.appearance());
        let scene = Rc::new(Scene::read(&self.link, cx));
        let title_count = scene.titles.titles.len();
        if self.file_list_state.item_count() != title_count {
            self.file_list_state.reset(title_count);
        }
        let dialog = collision_dialog::render(self, &scene, theme, cx)
            .or_else(|| collision_dialog::render_restart(self, &scene, theme, cx));
        base_text(div(), theme)
            .id("workspace")
            .role(gpui::Role::Group)
            .aria_label("AudioBook Boss")
            .key_context(if self.audio_panel.is_some() || self.selection_audio_open {
                "Workspace AudioPopover"
            } else {
                "Workspace"
            })
            .on_action(
                cx.listener(|view, _: &crate::shell::DismissAudio, window, cx| {
                    view.dismiss_audio(window, cx);
                }),
            )
            .track_focus(&self.focus)
            .on_action(cx.listener(|view, _: &SaveMetadata, _, cx| view.save(cx)))
            .on_action(cx.listener(|view, _: &OpenSettings, window, cx| {
                view.toggle_settings(window, cx);
            }))
            .relative()
            .size_full()
            .flex()
            .bg(color(theme.bg_main))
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
            .children(notices::quit_reminder(&scene, theme))
            .child(self.lookup_modal.clone())
            .child(self.settings_modal.clone())
            .child(self.remote_modal.clone())
    }
}

pub(crate) fn select_all_listener(cx: &Context<WorkspaceView>) -> SelectAllHandler {
    Box::new(cx.listener(|view, _: &SelectAllTitles, _, cx| view.select_all(cx)))
}

#[cfg(test)]
#[path = "workspace_tests.rs"]
mod tests;

#[cfg(test)]
#[path = "workspace/drivable_tests.rs"]
mod drivable_tests;

#[cfg(test)]
#[path = "workspace/visual_tests.rs"]
mod visual_tests;
