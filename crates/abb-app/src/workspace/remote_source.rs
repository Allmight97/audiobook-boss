mod actions;
mod audible;
mod audible_progress;
mod audible_row;
mod chrome;
mod format;
mod indexer;
mod indexer_row;
mod model;

use std::collections::HashMap;
use std::rc::Rc;

use abb_engine::app_settings::AcquisitionLane;
use abb_engine::remote_source::ProviderId;
use gpui::{
    div, App, Context, Entity, FocusHandle, IntoElement, Render, SharedString, Subscription,
    UniformListScrollHandle, Window,
};
use gpui_base::input::InputEvent;

use crate::link::SessionLink;
use crate::theme::Theme;
use crate::ui::cover_cache::CoverCache;
use crate::ui::dialog::ModalFocus;
use crate::ui::dropdown::{menu_toggle, MenuToggle};
use crate::ui::text_field::TextField;

pub(super) const PROVIDER_MENU: &str = "remote-source-provider";
pub(super) const SORT_MENU: &str = "remote-source-release-sort";

type OpenSettingsHandler = Rc<dyn Fn(&mut Window, &mut App)>;

pub struct RemoteSourceModal {
    pub(super) link: SessionLink,
    pub(super) covers: Entity<CoverCache>,
    pub(super) on_open_settings: OpenSettingsHandler,
    pub(super) focus: FocusHandle,
    modal: ModalFocus,
    pub(super) open_menu: Option<SharedString>,
    pub(super) handoff_field: TextField,
    pub(super) title_filter_field: TextField,
    pub(super) show_supplemental_pdf_only: bool,
    pub(super) hide_unavailable_titles: bool,
    pub(super) indexer_author_field: TextField,
    pub(super) indexer_title_field: TextField,
    pub(super) release_filter_field: TextField,
    pub(super) release_sort: model::ReleaseSort,
    pub(super) title_scroll: UniformListScrollHandle,
    pub(super) audible_error: Option<String>,
    pub(super) indexer_error: Option<String>,
    pub(super) detail_errors: HashMap<String, String>,
    _subscriptions: Vec<Subscription>,
}

impl RemoteSourceModal {
    pub fn new(
        link: SessionLink,
        covers: Entity<CoverCache>,
        on_open_settings: impl Fn(&mut Window, &mut App) + 'static,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let notify = Rc::new(cx.listener(|_, _: &(), _, cx| cx.notify()));
        let release_notify = Rc::clone(&notify);
        let handoff_field = TextField::new(
            "Audible sign-in handoff",
            "Final Amazon URL or handoff file path",
            |_, _, _| {},
            window,
            cx,
        );
        let title_filter_field = TextField::new(
            "Filter loaded titles",
            "Filter loaded titles",
            move |_, window, cx| notify(&(), window, cx),
            window,
            cx,
        );
        let indexer_author_field =
            TextField::new("Release author", "Author", |_, _, _| {}, window, cx);
        let indexer_title_field =
            TextField::new("Release title", "Title", |_, _, _| {}, window, cx);
        let release_filter_field = TextField::new(
            "Filter loaded releases",
            "Filter loaded releases",
            move |_, window, cx| release_notify(&(), window, cx),
            window,
            cx,
        );
        let search_on_enter = [&indexer_author_field, &indexer_title_field].map(|field| {
            cx.subscribe(field.state(), |view, _, event: &InputEvent, cx| {
                if matches!(event, InputEvent::PressEnter { .. }) {
                    view.search_releases(cx);
                }
            })
        });
        let parts = &link.parts;
        let mut subscriptions = vec![
            cx.observe(&parts.remote, |_, _, cx| cx.notify()),
            cx.observe(&parts.remote_library, |_, _, cx| cx.notify()),
            cx.observe(&parts.remote_acquisition, |_, _, cx| cx.notify()),
            cx.observe(&link.settings, |_, _, cx| cx.notify()),
            cx.observe(&covers, |_, _, cx| cx.notify()),
            cx.observe_window_appearance(window, |_, _, cx| cx.notify()),
        ];
        subscriptions.extend(search_on_enter);
        Self {
            link,
            covers,
            on_open_settings: Rc::new(on_open_settings),
            focus: cx.focus_handle(),
            modal: ModalFocus::Closed,
            open_menu: None,
            handoff_field,
            title_filter_field,
            show_supplemental_pdf_only: false,
            hide_unavailable_titles: false,
            indexer_author_field,
            indexer_title_field,
            release_filter_field,
            release_sort: model::ReleaseSort::Seeders,
            title_scroll: UniformListScrollHandle::new(),
            audible_error: None,
            indexer_error: None,
            detail_errors: HashMap::new(),
            _subscriptions: subscriptions,
        }
    }

    pub fn open(
        &mut self,
        lane: Option<AcquisitionLane>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let lane = lane.unwrap_or_else(|| {
            self.link
                .settings
                .read(cx)
                .value
                .settings
                .default_acquisition_lane
        });
        self.modal.open(&self.focus, window, cx);
        self.open_menu = None;
        self.select_lane(model::provider_from_lane(lane), cx);
        cx.notify();
    }

    pub fn close(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if !self.modal.close(window, cx) {
            return;
        }
        self.open_menu = None;
        cx.notify();
    }

    #[cfg(test)]
    pub fn is_open(&self) -> bool {
        self.modal.is_open()
    }

    pub(super) fn is_menu_open(&self, id: &str) -> bool {
        self.open_menu.as_deref() == Some(id)
    }

    pub(super) fn menu_toggle(&self, id: &'static str, cx: &Context<Self>) -> MenuToggle {
        menu_toggle(id, |view: &mut Self| &mut view.open_menu, cx)
    }
}

impl Render for RemoteSourceModal {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        if !self.modal.is_open() {
            return div().into_any_element();
        }
        let theme = Theme::for_appearance(window.appearance());
        let remote = self.link.parts.remote.read(cx).value.clone();
        let acquisition = self.link.parts.remote_acquisition.read(cx).value.clone();
        let connected = model::is_connected(&remote);
        let status = model::status_message(&remote, &acquisition, self.lane_error(remote.lane));
        let lane_toolbar = match remote.lane {
            ProviderId::Audible => Some(audible::toolbar(self, &remote, connected, theme, cx)),
            ProviderId::Indexer => indexer::toolbar(self, &remote, connected, theme, cx),
        };
        let lane_body = match remote.lane {
            ProviderId::Audible => audible::body(self, &remote, &acquisition, connected, theme, cx),
            ProviderId::Indexer => indexer::body(self, &remote, connected, theme, cx),
        };
        chrome::render_modal(
            self,
            &remote,
            chrome::ModalContent {
                connected,
                status,
                lane_toolbar,
                lane_body,
            },
            theme,
            cx,
        )
    }
}

#[cfg(test)]
#[path = "remote_source_tests.rs"]
mod tests;
