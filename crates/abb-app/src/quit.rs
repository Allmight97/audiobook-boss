use std::sync::{Mutex, PoisonError};

use abb_engine::{QuitConsent, RunningWork, ShutdownOutcome};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum QuitPhase {
    #[default]
    Running,
    Asking,
    ShuttingDown,
    Exiting,
}

pub enum QuitInput {
    Request,
    QuitAnyway(QuitConsent),
}

#[derive(Debug, PartialEq)]
pub enum QuitAction {
    Ask(RunningWork),
    ShutDown,
    Nothing,
    Release,
}

#[derive(Default)]
pub struct Quit {
    phase: Mutex<QuitPhase>,
}

impl Quit {
    pub fn advance(
        &self,
        input: QuitInput,
        close_for_quit: impl FnOnce(&QuitConsent) -> Result<(), RunningWork>,
    ) -> QuitAction {
        let mut phase = self.phase.lock().unwrap_or_else(PoisonError::into_inner);
        let close = |consent: &QuitConsent| match close_for_quit(consent) {
            Ok(()) => (QuitPhase::ShuttingDown, QuitAction::ShutDown),
            Err(running) => (QuitPhase::Asking, QuitAction::Ask(running)),
        };
        let (next, action) = match (*phase, input) {
            (QuitPhase::Running, QuitInput::Request) => close(&QuitConsent::default()),
            (QuitPhase::Asking, QuitInput::QuitAnyway(consent)) => close(&consent),
            (QuitPhase::Exiting, QuitInput::Request) => (QuitPhase::Exiting, QuitAction::Release),
            (current, _) => (current, QuitAction::Nothing),
        };
        *phase = next;
        action
    }

    pub fn keep_open(&self) {
        let mut phase = self.phase.lock().unwrap_or_else(PoisonError::into_inner);
        if *phase == QuitPhase::Asking {
            *phase = QuitPhase::Running;
        }
    }

    pub fn commit_exit(&self) {
        let mut phase = self.phase.lock().unwrap_or_else(PoisonError::into_inner);
        if *phase == QuitPhase::ShuttingDown {
            *phase = QuitPhase::Exiting;
        }
    }

    pub fn exit_committed(&self) -> bool {
        *self.phase.lock().unwrap_or_else(PoisonError::into_inner) == QuitPhase::Exiting
    }
}

pub const SHUTDOWN_WAIT: std::time::Duration = std::time::Duration::from_secs(15);

#[derive(Debug)]
pub enum ShutdownWait<T> {
    Finished(T),
    QuitChosen,
}

pub async fn settle_or_ask<T, A>(
    shutdown: impl std::future::Future<Output = T>,
    mut keep_waiting: impl FnMut() -> A,
) -> ShutdownWait<T>
where
    A: std::future::Future<Output = bool>,
{
    tokio::pin!(shutdown);
    loop {
        if let Ok(outcome) = tokio::time::timeout(SHUTDOWN_WAIT, &mut shutdown).await {
            return ShutdownWait::Finished(outcome);
        }
        if !keep_waiting().await {
            return ShutdownWait::QuitChosen;
        }
    }
}

pub async fn quit_when_saved<S, W, R>(
    mut shutdown: impl FnMut() -> S,
    mut keep_waiting: impl FnMut() -> W,
    mut retry_save: impl FnMut(String) -> R,
) where
    S: std::future::Future<Output = ShutdownOutcome>,
    W: std::future::Future<Output = bool>,
    R: std::future::Future<Output = bool>,
{
    loop {
        match settle_or_ask(shutdown(), &mut keep_waiting).await {
            ShutdownWait::Finished(ShutdownOutcome::Settled) => break,
            ShutdownWait::Finished(ShutdownOutcome::SettingsUnsaved { error }) => {
                if !retry_save(error.message).await {
                    log::warn!("Quit with unsaved settings, at the user's choice");
                    break;
                }
            }
            ShutdownWait::QuitChosen => {
                log::warn!("Quit before the engine settled, at the user's choice");
                break;
            }
        }
    }
}

pub fn settle_unheld_exit(
    quit: &Quit,
    settle_within: impl FnOnce(std::time::Duration) -> Option<ShutdownOutcome>,
) {
    if quit.exit_committed() {
        return;
    }
    log::warn!("Quit arrived past the hold, so ABB asked nothing and settles what it can");
    match settle_within(SHUTDOWN_WAIT) {
        Some(ShutdownOutcome::Settled) => {}
        Some(ShutdownOutcome::SettingsUnsaved { error }) => {
            log::error!("Quit with unsaved settings: {}", error.message);
        }
        None => log::error!("Quit before the engine settled"),
    }
}

fn plural(count: usize, one: &str, many: &str) -> String {
    format!("{count} {}", if count == 1 { one } else { many })
}

#[derive(Debug, PartialEq)]
pub struct QuitPrompt {
    pub title: &'static str,
    pub message: String,
}

fn exports_text(running: &RunningWork) -> Option<String> {
    (running.exports > 0).then(|| {
        let exports = plural(running.exports, "export is", "exports are");
        if running.waiting_writes == 0 {
            format!("{exports} still running. Quitting cancels them.")
        } else {
            format!(
                "{exports} still running, and metadata changes for {} wait for them. \
                 Quitting cancels the exports and saves those changes first.",
                plural(running.waiting_writes, "file", "files")
            )
        }
    })
}

fn downloads_text(running: &RunningWork) -> Option<String> {
    (running.acquisitions > 0).then(|| {
        format!(
            "{} still running. Quitting stops {} and discards what was downloaded.",
            plural(
                running.acquisitions,
                "Audible download is",
                "Audible downloads are"
            ),
            if running.acquisitions == 1 {
                "it"
            } else {
                "them"
            }
        )
    })
}

fn unsaved_edits_text(running: &RunningWork) -> Option<String> {
    (running.edited_titles > 0).then(|| {
        format!(
            "{} metadata edits that aren't saved. Quitting discards them.",
            plural(running.edited_titles, "title has", "titles have")
        )
    })
}

pub fn quit_prompt(running: &RunningWork) -> QuitPrompt {
    let waiting = (running.exports == 0 && running.waiting_writes > 0).then(|| {
        format!(
            "Metadata changes for {} wait to be saved. Quitting saves them first.",
            plural(running.waiting_writes, "file", "files")
        )
    });
    let work = [
        ("Exports are still running", exports_text(running)),
        ("Saves are still waiting", waiting),
        ("Downloads are still running", downloads_text(running)),
    ];
    let edits = ("Metadata edits aren't saved", unsaved_edits_text(running));
    let running_kinds = work.iter().filter(|(_, text)| text.is_some()).count();
    let reasons: Vec<(&'static str, String)> = work
        .into_iter()
        .chain([edits])
        .filter_map(|(title, text)| Some((title, text?)))
        .collect();
    let title = if running_kinds > 1 {
        "Work is still running"
    } else {
        reasons.first().map_or("Quit ABB?", |(title, _)| title)
    };
    let texts: Vec<String> = reasons.into_iter().map(|(_, text)| text).collect();
    QuitPrompt {
        title,
        message: texts.join(" "),
    }
}

#[cfg(test)]
#[path = "quit_tests.rs"]
mod tests;
