mod audio_defaults;
mod controls;
mod general;
mod indexer;
mod labels;
mod startup;

use std::rc::Rc;
use std::time::Duration;

use abb_engine::app_settings::SettingsIntent;
use abb_engine::remote_source::RemoteUiIntent;
use abb_engine::session::SessionIntent;
use gpui::{
    div, prelude::*, px, App, Context, FocusHandle, IntoElement, Render, SharedString,
    Subscription, Task, Window,
};

use controls::{checkbox_option, radio_option, rule, section};

use crate::link::SessionLink;
use crate::theme::Theme;
use crate::ui::dialog::{dialog, DialogSlots};
use crate::ui::text_field::TextField;
use crate::ui::{action_button, button, Tone};

const RESET_CONFIRM_MS: u64 = 4000;

type CloseHandler = Rc<dyn Fn(&mut Window, &mut App)>;
pub(super) type MenuToggle = Box<dyn Fn(bool, &mut Window, &mut App)>;

pub struct AppSettingsModal {
    link: SessionLink,
    on_close: CloseHandler,
    focus: FocusHandle,
    open: bool,
    open_menu: Option<SharedString>,
    indexer_help_open: bool,
    reset_confirming: bool,
    reset_timer: Option<Task<()>>,
    indexer_url_field: TextField,
    indexer_api_key_field: TextField,
    _subscriptions: Vec<Subscription>,
}

impl AppSettingsModal {
    pub fn new(
        link: SessionLink,
        on_close: impl Fn(&mut Window, &mut App) + 'static,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let url_link = link.clone();
        let indexer_url_field = TextField::new(
            "https://prowlarr.example.com",
            move |value, _, cx| {
                url_link
                    .dispatch_session(
                        SessionIntent::Remote {
                            intent: RemoteUiIntent::EditConnection {
                                base_url: Some(value.to_string()),
                                category_ids: None,
                                api_key: None,
                            },
                        },
                        cx,
                    )
                    .detach();
            },
            window,
            cx,
        );
        let key_link = link.clone();
        let indexer_api_key_field = TextField::password(
            "Enter API key",
            move |value, _, cx| {
                key_link
                    .dispatch_session(
                        SessionIntent::Remote {
                            intent: RemoteUiIntent::EditConnection {
                                base_url: None,
                                category_ids: None,
                                api_key: Some(value.to_string()),
                            },
                        },
                        cx,
                    )
                    .detach();
            },
            window,
            cx,
        );
        let subscriptions = vec![
            cx.observe(&link.settings, |_, _, cx| cx.notify()),
            cx.observe(&link.parts.audio, |_, _, cx| cx.notify()),
            cx.observe(&link.parts.remote, |_, _, cx| cx.notify()),
            cx.observe_window_appearance(window, |_, _, cx| cx.notify()),
        ];
        Self {
            link,
            on_close: Rc::new(on_close),
            focus: cx.focus_handle(),
            open: false,
            open_menu: None,
            indexer_help_open: false,
            reset_confirming: false,
            reset_timer: None,
            indexer_url_field,
            indexer_api_key_field,
            _subscriptions: subscriptions,
        }
    }

    pub fn set_open(&mut self, open: bool, window: &mut Window, cx: &mut Context<Self>) {
        let changed = self.open != open;
        self.open = open;
        if open {
            self.focus.focus(window, cx);
            if changed {
                self.dispatch_session(
                    SessionIntent::Remote {
                        intent: RemoteUiIntent::LoadConnection,
                    },
                    cx,
                );
            }
        } else {
            self.open_menu = None;
            self.indexer_help_open = false;
            self.cancel_reset_confirm(cx);
        }
        cx.notify();
    }

    #[cfg(test)]
    pub fn is_open(&self) -> bool {
        self.open
    }

    pub(super) fn dispatch_session(&self, intent: SessionIntent, cx: &mut Context<Self>) {
        self.link.dispatch_session(intent, cx).detach();
    }

    pub(super) fn dispatch_settings(&self, intent: SettingsIntent, cx: &mut Context<Self>) {
        self.link.dispatch_settings(intent, cx).detach();
    }

    pub(super) fn is_menu_open(&self, id: &str) -> bool {
        self.open_menu.as_deref() == Some(id)
    }

    pub(super) fn set_menu(&mut self, id: SharedString, open: bool, cx: &mut Context<Self>) {
        if open {
            self.open_menu = Some(id);
        } else if self.open_menu.as_ref() == Some(&id) {
            self.open_menu = None;
        }
        cx.notify();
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

    pub(super) fn toggle_indexer_help(&mut self, cx: &mut Context<Self>) {
        self.indexer_help_open = !self.indexer_help_open;
        cx.notify();
    }

    pub(super) fn request_reset_confirm(&mut self, cx: &mut Context<Self>) {
        self.reset_confirming = true;
        let timer = cx
            .background_executor()
            .timer(Duration::from_millis(RESET_CONFIRM_MS));
        self.reset_timer = Some(cx.spawn(async move |view, cx| {
            timer.await;
            let cleared = view.update(cx, |view, cx| {
                view.reset_confirming = false;
                view.reset_timer = None;
                cx.notify();
            });
            if cleared.is_err() {
                log::debug!("Settings modal closed before reset confirmation expired");
            }
        }));
        cx.notify();
    }

    pub(super) fn cancel_reset_confirm(&mut self, cx: &mut Context<Self>) {
        self.reset_confirming = false;
        self.reset_timer = None;
        cx.notify();
    }

    pub(super) fn confirm_reset(&mut self, cx: &mut Context<Self>) {
        self.cancel_reset_confirm(cx);
        self.dispatch_settings(SettingsIntent::Reset, cx);
    }

    fn dismiss(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.indexer_help_open {
            self.indexer_help_open = false;
            cx.notify();
        } else {
            let close = Rc::clone(&self.on_close);
            close(window, cx);
        }
    }

    #[cfg(test)]
    pub(super) fn indexer_url_field(&self) -> &TextField {
        &self.indexer_url_field
    }

    #[cfg(test)]
    pub(super) fn indexer_api_key_field(&self) -> &TextField {
        &self.indexer_api_key_field
    }
}

impl Render for AppSettingsModal {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        if !self.open {
            return div().into_any_element();
        }
        let theme = Theme::for_appearance(window.appearance());
        let settings = self.link.settings.read(cx).value.clone();
        let audio = self.link.parts.audio.read(cx).value.clone();
        let remote = self.link.parts.remote.read(cx).value.clone();
        self.indexer_url_field
            .sync(&remote.connection.base_url, window, cx);
        if !remote.connection.api_key_entered {
            self.indexer_api_key_field.sync("", window, cx);
        }
        let close_click = Rc::clone(&self.on_close);
        let dismiss = cx.listener(|view, _: &(), window, cx| view.dismiss(window, cx));
        let body = div()
            .flex()
            .flex_col()
            .gap(px(12.0))
            .children(general::persistence_notice(&settings, theme, cx))
            .child(audio_defaults::render(self, &audio, theme, cx))
            .child(rule(theme))
            .child(general::power(&settings, theme, cx))
            .child(rule(theme))
            .child(general::quitting(&settings, theme, cx))
            .child(rule(theme))
            .child(general::decoding(&settings, theme, cx))
            .child(rule(theme))
            .child(general::import_lane(&settings, theme, cx))
            .child(rule(theme))
            .child(indexer::render(self, &remote.connection, theme, cx))
            .child(rule(theme))
            .child(startup::startup(&settings, theme, cx))
            .child(rule(theme))
            .child(startup::reset(self, theme, cx))
            .into_any_element();
        let footer = action_button(
            button("app-settings-close", "Close", Tone::Secondary, theme)
                .debug_selector(|| "app-settings-close".into()),
            true,
            move |_, window, cx| close_click(window, cx),
        )
        .into_any_element();
        dialog(
            "app-settings-modal",
            &self.focus,
            DialogSlots {
                title: "App Settings".into(),
                body,
                footer,
            },
            theme,
            move |window, cx| dismiss(&(), window, cx),
        )
        .into_any_element()
    }
}

#[cfg(test)]
#[path = "settings_dialog_tests.rs"]
mod tests;
