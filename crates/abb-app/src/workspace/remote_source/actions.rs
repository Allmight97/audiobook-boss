use abb_engine::remote_source::{ProviderId, RemoteUiIntent};
use abb_engine::session::{SessionIntent, SessionOutcome};
use gpui::{Context, Window};

use super::RemoteSourceModal;

impl RemoteSourceModal {
    pub(super) fn select_lane(&mut self, lane: ProviderId, cx: &mut Context<Self>) {
        self.clear_lane_error(lane);
        self.open_menu = None;
        self.dispatch_remote(RemoteUiIntent::SelectLane { lane }, cx);
    }

    pub(super) fn dispatch_remote(&mut self, intent: RemoteUiIntent, cx: &mut Context<Self>) {
        let lane = self.link.parts.remote.read(cx).value.lane;
        self.clear_lane_error(lane);
        self.link
            .dispatch_session(SessionIntent::Remote { intent }, cx)
            .detach();
    }

    pub(super) fn start_audible_auth(&mut self, cx: &mut Context<Self>) {
        self.clear_lane_error(ProviderId::Audible);
        let task = self.link.dispatch_session(
            SessionIntent::Remote {
                intent: RemoteUiIntent::StartAuth,
            },
            cx,
        );
        cx.spawn(async move |view, cx| {
            let Some(SessionOutcome::RemoteAuthStarted { authorization }) = task.await else {
                return;
            };
            let url = authorization.authorization_url;
            let opened = cx
                .background_executor()
                .spawn(async move { crate::platform::open_url(&url) })
                .await;
            if let Err(error) = opened {
                let message = format!("Could not open Audible sign-in page: {error}");
                let settled = view.update(cx, |view, cx| {
                    view.set_lane_error(ProviderId::Audible, message.clone());
                    view.link.refuse(message, cx);
                    cx.notify();
                });
                if settled.is_err() {
                    log::warn!("Audible sign-in URL error arrived after modal closed");
                }
            }
        })
        .detach();
    }

    pub(super) fn complete_audible_auth(&mut self, cx: &mut Context<Self>) {
        let raw = self.handoff_field.value(cx);
        let trimmed = raw.trim();
        let response_url_handoff_path = (!trimmed.is_empty()).then(|| trimmed.to_string());
        self.dispatch_remote(
            RemoteUiIntent::CompleteAuth {
                response_url_handoff_path,
            },
            cx,
        );
    }

    pub(super) fn search_releases(&mut self, cx: &mut Context<Self>) {
        if self.link.parts.remote.read(cx).value.busy {
            return;
        }
        let author = self.indexer_author_field.value(cx).to_string();
        let title = self.indexer_title_field.value(cx).to_string();
        self.detail_errors.clear();
        self.dispatch_remote(RemoteUiIntent::SearchReleases { author, title }, cx);
    }

    pub(super) fn open_detail_url(&mut self, key: String, url: String, cx: &mut Context<Self>) {
        self.detail_errors.remove(&key);
        cx.notify();
        cx.spawn(async move |view, cx| {
            let opened = cx
                .background_executor()
                .spawn(async move { crate::platform::open_url(&url) })
                .await;
            if let Err(error) = opened {
                let message = format!("Could not open the source page: {error}");
                let settled = view.update(cx, |view, cx| {
                    view.detail_errors.insert(key, message.clone());
                    view.link.refuse(message, cx);
                    cx.notify();
                });
                if settled.is_err() {
                    log::warn!("Release detail URL error arrived after modal closed");
                }
            }
        })
        .detach();
    }

    pub(super) fn open_settings(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.close(window, cx);
        (self.on_open_settings)(window, cx);
    }

    pub(super) fn lane_error(&self, lane: ProviderId) -> Option<&str> {
        match lane {
            ProviderId::Audible => self.audible_error.as_deref(),
            ProviderId::Indexer => self.indexer_error.as_deref(),
        }
    }

    fn set_lane_error(&mut self, lane: ProviderId, message: String) {
        match lane {
            ProviderId::Audible => self.audible_error = Some(message),
            ProviderId::Indexer => self.indexer_error = Some(message),
        }
    }

    fn clear_lane_error(&mut self, lane: ProviderId) {
        match lane {
            ProviderId::Audible => self.audible_error = None,
            ProviderId::Indexer => self.indexer_error = None,
        }
    }
}
