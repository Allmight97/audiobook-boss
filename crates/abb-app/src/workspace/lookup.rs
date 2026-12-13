mod controls;
mod formatting;
mod results;

use std::cell::Cell;
use std::path::PathBuf;
use std::rc::Rc;

use abb_engine::session::{LookupSnapshot, SessionIntent};
use gpui::{
    div, prelude::*, px, App, Context, Entity, FocusHandle, IntoElement, Render, SharedString,
    Subscription, Window,
};
use gpui_base::input::InputEvent;

use crate::link::SessionLink;
use crate::theme::{color, Theme};
use crate::ui::cover_cache::CoverCache;
use crate::ui::dialog::{dialog, DialogSlots};
use crate::ui::text_field::TextField;
use crate::ui::{action_button, button, muted, Tone};
use formatting::{queue_context, status_message, StatusTone};

const MODAL_ID: &str = "metadata-lookup-modal";

pub(super) type MenuToggle = Box<dyn Fn(bool, &mut Window, &mut App)>;

pub struct MetadataLookupModal {
    link: SessionLink,
    covers: Entity<CoverCache>,
    focus: FocusHandle,
    title_query: TextField,
    author_query: TextField,
    syncing: Rc<Cell<bool>>,
    open_menu: Option<SharedString>,
    was_open: bool,
    last_path: Option<PathBuf>,
    _subscriptions: Vec<Subscription>,
}

impl MetadataLookupModal {
    pub fn new(
        link: SessionLink,
        covers: Entity<CoverCache>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let syncing = Rc::new(Cell::new(false));
        let title_query = query_field(
            "Book title or ASIN (e.g., B01234ABCD)",
            link.clone(),
            Rc::clone(&syncing),
            |value| SessionIntent::LookupSetTitleQuery { value },
            window,
            cx,
        );
        let author_query = query_field(
            "Author",
            link.clone(),
            Rc::clone(&syncing),
            |value| SessionIntent::LookupSetAuthorQuery { value },
            window,
            cx,
        );
        let enter_title = submit_on_enter(&title_query, link.clone(), window, cx);
        let enter_author = submit_on_enter(&author_query, link.clone(), window, cx);
        let lookup_part = link.parts.lookup.clone();
        let lookup_subscription =
            cx.observe_in(&lookup_part, window, |view, lookup, window, cx| {
                let snapshot = lookup.read(cx).value.clone();
                view.on_snapshot(&snapshot, window, cx);
                cx.notify();
            });
        let covers_subscription = cx.observe(&covers, |_, _, cx| cx.notify());
        let appearance = cx.observe_window_appearance(window, |_, _, cx| cx.notify());
        let focus = cx.focus_handle();
        let initial = link.parts.lookup.read(cx).value.clone();
        let mut modal = Self {
            link,
            covers,
            focus,
            title_query,
            author_query,
            syncing,
            open_menu: None,
            was_open: false,
            last_path: None,
            _subscriptions: vec![
                lookup_subscription,
                covers_subscription,
                appearance,
                enter_title,
                enter_author,
            ],
        };
        modal.on_snapshot(&initial, window, cx);
        modal
    }

    pub(super) fn covers(&self) -> &Entity<CoverCache> {
        &self.covers
    }

    pub(super) fn title_query(&self) -> &TextField {
        &self.title_query
    }

    pub(super) fn author_query(&self) -> &TextField {
        &self.author_query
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
        let id = id.into();
        let listener = cx.listener(move |view: &mut Self, open: &bool, _, cx| {
            view.set_menu(id.clone(), *open, cx);
        });
        Box::new(move |open, window, cx| listener(&open, window, cx))
    }

    fn set_menu(&mut self, id: SharedString, open: bool, cx: &mut Context<Self>) {
        if open {
            self.open_menu = Some(id);
        } else if self.open_menu.as_ref() == Some(&id) {
            self.open_menu = None;
        }
        cx.notify();
    }

    fn on_snapshot(&mut self, snapshot: &LookupSnapshot, window: &mut Window, cx: &mut App) {
        let current_path = snapshot
            .queue_position
            .as_ref()
            .map(|position| position.path.clone());
        let opened = snapshot.open && !self.was_open;
        let path_changed = current_path != self.last_path;
        if opened {
            self.focus.focus(window, cx);
            self.open_menu = None;
        } else if !snapshot.open && self.was_open {
            self.open_menu = None;
        }
        self.was_open = snapshot.open;
        self.last_path = current_path;
        self.sync_queries(snapshot, opened || path_changed, window, cx);
    }

    fn sync_queries(
        &self,
        snapshot: &LookupSnapshot,
        force: bool,
        window: &mut Window,
        cx: &mut App,
    ) {
        self.syncing.set(true);
        if force {
            self.title_query.state().update(cx, |state, cx| {
                state.set_value(snapshot.title_query.clone(), window, cx);
            });
            self.author_query.state().update(cx, |state, cx| {
                state.set_value(snapshot.author_query.clone(), window, cx);
            });
        } else {
            self.title_query.sync(&snapshot.title_query, window, cx);
            self.author_query.sync(&snapshot.author_query, window, cx);
        }
        self.syncing.set(false);
    }
}

impl Render for MetadataLookupModal {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let lookup = self.link.parts.lookup.read(cx).value.clone();
        if !lookup.open {
            return div().into_any_element();
        }
        self.sync_queries(&lookup, false, window, cx);
        let theme = Theme::for_appearance(window.appearance());
        let status = status_message(lookup.status.as_ref());
        let status_color = match status.tone {
            StatusTone::Error => theme.text_error,
            StatusTone::Success => theme.text_primary,
            StatusTone::Info => theme.text_secondary,
        };
        let body = div()
            .flex()
            .flex_col()
            .gap(px(8.0))
            .child(controls::render_controls(self, &lookup, theme, cx))
            .child(
                muted(queue_context(lookup.queue_position.as_ref()), theme)
                    .debug_selector(|| "metadata-lookup-context".into()),
            )
            .children((!status.text.is_empty()).then(|| {
                div()
                    .debug_selector(|| "metadata-lookup-status".into())
                    .text_sm()
                    .text_color(color(status_color))
                    .child(SharedString::from(status.text))
            }))
            .child(results::render_results(self, &lookup, theme, cx))
            .into_any_element();
        let footer = action_button(
            button("metadata-lookup-close", "Close", Tone::Secondary, theme)
                .debug_selector(|| "metadata-lookup-close".into()),
            true,
            cx.listener(|view, _, _, cx| view.dispatch(SessionIntent::LookupClose, cx)),
        )
        .into_any_element();
        let dismiss = cx.listener(|view, _: &(), _, cx| {
            view.dispatch(SessionIntent::LookupClose, cx);
        });
        dialog(
            MODAL_ID,
            &self.focus,
            DialogSlots {
                title: "Find Metadata Online".into(),
                body,
                footer,
            },
            theme,
            move |window, cx| dismiss(&(), window, cx),
        )
        .into_any_element()
    }
}

fn query_field(
    placeholder: &'static str,
    link: SessionLink,
    syncing: Rc<Cell<bool>>,
    build_intent: impl Fn(String) -> SessionIntent + 'static,
    window: &mut Window,
    cx: &mut App,
) -> TextField {
    TextField::new(
        placeholder,
        move |value, _, cx| {
            if syncing.get() {
                return;
            }
            link.dispatch_session(build_intent(value.to_string()), cx)
                .detach();
        },
        window,
        cx,
    )
}

fn submit_on_enter(
    field: &TextField,
    link: SessionLink,
    window: &mut Window,
    cx: &mut App,
) -> Subscription {
    window.subscribe(field.state(), cx, move |_, event, _, cx| match event {
        InputEvent::PressEnter { .. } => {
            link.dispatch_session(SessionIntent::LookupSearch, cx)
                .detach();
        }
        InputEvent::Change | InputEvent::Focus | InputEvent::Blur => {}
    })
}

#[cfg(test)]
#[path = "lookup_tests.rs"]
mod tests;
