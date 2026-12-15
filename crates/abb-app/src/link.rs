use std::path::PathBuf;
use std::rc::Rc;

use abb_engine::app_settings::{SettingsIntent, SettingsOutcome, SettingsReply};
use abb_engine::session::{SessionIntent, SessionOutcome, SessionReply};
use abb_engine::work_runtime::OperationId;
use abb_engine::{AppErrorCategory, EngineEvent, QuitConsent, QuitPress, RunningWork};
use gpui::{App, AppContext, Entity, Task};

use crate::bridge::EngineBridge;
use crate::quit::Quit;
use crate::store::{
    offer, remind_of_quit, NoticeStore, Part, SessionParts, SettingsStore, WorkStore,
};

pub const SAVE_RUNNING_NOTICE: &str = "A Save is running. Try again when it finishes.";
pub const EDIT_LOST_NOTICE: &str = "Your edit was not applied because the selection changed.";

pub fn refusal_notice(outcome: &SessionOutcome) -> Option<String> {
    match outcome {
        SessionOutcome::DraftRejected { message: None } => Some(SAVE_RUNNING_NOTICE.to_string()),
        SessionOutcome::DraftRejected {
            message: Some(message),
        } => Some(message.clone()),
        SessionOutcome::EditLost => Some(EDIT_LOST_NOTICE.to_string()),
        SessionOutcome::Rejected { error } if error.category == AppErrorCategory::Cancellation => {
            None
        }
        SessionOutcome::Rejected { error } => Some(error.message.clone()),
        SessionOutcome::Applied
        | SessionOutcome::ReviewRemoval(_)
        | SessionOutcome::RemoteSaved
        | SessionOutcome::RemoteAuthStarted { .. }
        | SessionOutcome::CoverLoadFailed
        | SessionOutcome::PreviewOutput { .. }
        | SessionOutcome::Superseded => None,
    }
}

#[derive(Clone)]
pub struct SessionLink {
    pub(crate) bridge: Rc<EngineBridge>,
    pub parts: Rc<SessionParts>,
    pub work: Entity<WorkStore>,
    pub settings: Entity<SettingsStore>,
    pub notices: Entity<NoticeStore>,
}

impl SessionLink {
    pub fn new(bridge: Rc<EngineBridge>, cx: &mut App) -> Result<Self, String> {
        let parts = Rc::new(SessionParts::new(bridge.session_snapshot(), cx)?);
        let work = Part::new(bridge.list_work_operations());
        let settings = Part::new(bridge.settings_snapshot());
        Ok(Self {
            bridge,
            parts,
            work: cx.new(|_| work),
            settings: cx.new(|_| settings),
            notices: cx.new(|_| NoticeStore::default()),
        })
    }

    pub fn dispatch_session(
        &self,
        intent: SessionIntent,
        cx: &mut App,
    ) -> Task<Option<SessionOutcome>> {
        match self.bridge.begin_session(intent).try_finish() {
            Ok(reply) => Task::ready(Some(self.apply_reply(reply, cx))),
            Err(run) => {
                let reply = self.bridge.spawn(run.finish());
                let link = self.clone();
                cx.spawn(async move |cx| {
                    let reply = reply.await;
                    cx.update(|cx| match reply {
                        Ok(reply) => Some(link.apply_reply(reply, cx)),
                        Err(error) => {
                            link.refuse(format!("That change couldn't be applied: {error}"), cx);
                            None
                        }
                    })
                })
            }
        }
    }

    pub fn take_preview_output(&self, run_id: String, cx: &mut App) -> Task<Option<String>> {
        let outcome = self.dispatch_session(SessionIntent::TakePreviewOutput { run_id }, cx);
        cx.spawn(async move |_| {
            if let Some(SessionOutcome::PreviewOutput { path }) = outcome.await {
                path
            } else {
                None
            }
        })
    }

    pub fn apply_reply(&self, reply: SessionReply, cx: &mut App) -> SessionOutcome {
        self.parts.apply_session_update(reply.update, cx);
        if let SessionOutcome::ReviewRemoval(review) = &reply.outcome {
            let review = review.clone();
            let link = self.clone();
            cx.spawn(async move |cx| {
                let count = review.count();
                let noun = if count == 1 { "title" } else { "titles" };
                let edited = review.edited_count();
                let warning =
                    "Unsaved metadata changes will be discarded. Source files will stay on disk.";
                let (title, message) = if edited == count {
                    (
                        format!("Remove {count} {noun} with unsaved edits?"),
                        warning.to_owned(),
                    )
                } else {
                    let subject = if edited == 1 {
                        "title has"
                    } else {
                        "titles have"
                    };
                    (
                        format!("Remove {count} titles?"),
                        format!("{edited} {subject} unsaved edits. {warning}"),
                    )
                };
                let answer =
                    cx.update(|cx| crate::shell::ask(&title, &message, "Remove", "Cancel", cx));
                if answer.await == Some(true) {
                    cx.update(|cx| {
                        link.dispatch_session(SessionIntent::ConfirmRemoval(review), cx)
                            .detach()
                    });
                }
            })
            .detach();
        }
        if let Some(notice) = refusal_notice(&reply.outcome) {
            self.refuse(notice, cx);
        }
        reply.outcome
    }

    pub fn dispatch_settings(&self, intent: SettingsIntent, cx: &mut App) -> Task<()> {
        let run = self.bridge.begin_settings(intent);
        let reply = self.bridge.spawn(run.finish());
        let link = self.clone();
        cx.spawn(async move |cx| {
            let reply = reply.await;
            cx.update(|cx| match reply {
                Ok(reply) => link.apply_settings_reply(reply, cx),
                Err(error) => link.refuse(format!("That setting couldn't be applied: {error}"), cx),
            });
        })
    }

    fn apply_settings_reply(&self, reply: SettingsReply, cx: &mut App) {
        offer(&self.settings, reply.snapshot, cx);
        match reply.outcome {
            SettingsOutcome::Applied => {}
            SettingsOutcome::Rejected { error } => self.refuse(error.message, cx),
        }
    }

    pub fn path_text(&self, path: &std::path::Path, cx: &mut App) -> Option<String> {
        let Some(text) = path.to_str() else {
            self.refuse(
                "This path is not valid UTF-8. Rename the file or folder and try again.".into(),
                cx,
            );
            return None;
        };
        Some(text.to_owned())
    }

    pub fn refuse(&self, message: String, cx: &mut App) {
        log::warn!("Refused change: {message}");
        self.notices.update(cx, |notices, cx| {
            notices.refuse(message);
            cx.notify();
        });
    }

    pub fn dismiss_refusal(&self, cx: &mut App) {
        self.notices.update(cx, |notices, cx| {
            notices.dismiss_refusal();
            cx.notify();
        });
    }

    pub fn drain_events(&self, cx: &mut App) {
        while let Some(event) = self.bridge.next_event() {
            self.apply_event(event, cx);
        }
    }

    pub(crate) fn apply_event(&self, event: EngineEvent, cx: &mut App) {
        match event {
            EngineEvent::Session(update) => self.parts.apply_session_update(update, cx),
            EngineEvent::WorkOperations(update) => {
                if update.revision > self.work.read(cx).revision {
                    offer(&self.work, self.bridge.list_work_operations(), cx);
                }
            }
            EngineEvent::Settings(snapshot) => offer(&self.settings, *snapshot, cx),
            EngineEvent::QuitPressAgain { window_ms } => {
                remind_of_quit(&self.notices, window_ms, cx);
            }
        }
    }

    pub fn pump_events(&self, cx: &mut App) -> Task<()> {
        let link = self.clone();
        cx.spawn(async move |cx| loop {
            cx.update(|cx| link.drain_events(cx));
            link.bridge.events_waiting().await;
        })
    }

    pub fn cancel_work_operation(
        &self,
        operation_id: OperationId,
        child_job_id: Option<String>,
        cx: &mut App,
    ) {
        if let Err(error) = self
            .bridge
            .cancel_work_operation(operation_id, child_job_id)
        {
            self.refuse(error.to_string(), cx);
        }
    }

    pub fn cover_by_address(
        &self,
        address: String,
    ) -> tokio::task::JoinHandle<abb_engine::Result<Option<std::sync::Arc<[u8]>>>> {
        self.bridge.cover_by_address(address)
    }

    pub fn open_audio_files(&self, paths: Vec<PathBuf>, cx: &mut App) -> Task<()> {
        let opened = self.bridge.open_audio_files(paths);
        let link = self.clone();
        cx.spawn(async move |cx| {
            let failure = match opened.await {
                Ok(Ok(())) => return,
                Ok(Err(error)) => error.to_string(),
                Err(error) => error.to_string(),
            };
            log::warn!("Opened audio files were not imported: {failure}");
            cx.update(|cx| link.refuse(format!("Opened files were not imported: {failure}"), cx));
        })
    }

    pub fn quit_pressed(&self) -> QuitPress {
        self.bridge.quit_pressed()
    }

    pub fn close_for_quit(&self, consent: &QuitConsent) -> Result<(), RunningWork> {
        self.bridge.close_for_quit(consent)
    }

    pub fn shutdown(
        &self,
    ) -> impl std::future::Future<Output = abb_engine::ShutdownOutcome> + use<> {
        self.bridge.shutdown()
    }

    pub fn settle_unheld_exit(&self, quit: &Quit) {
        crate::quit::settle_unheld_exit(quit, |wait| self.bridge.shutdown_within(wait));
    }
}
