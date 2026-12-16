use std::path::PathBuf;
use std::sync::{Arc, Mutex, PoisonError, RwLock, Weak};

use super::edit_stamp::TEMPLATE_PAUSE;
use super::recovery::SaveSource;
use super::SettingsUnit;
use super::{
    storage, AcquisitionLane, AppSettings, ConcurrencyPreference, EditStamp, EncoderDefaults,
    IndexerConnection, LatestEdit, OutputDefaults, PinnedDefaults, SettingsRecovery,
    StartupBehavior,
};
use crate::ManagedJobRegistry;
use crate::{AppError, AppErrorEnvelope};
use abb_media_pipeline::audio::AacDecoder;
use abb_media_pipeline::power::PowerManager;
use abb_media_pipeline::processing::{JobRegistry, MaxConcurrentJobsCapabilities};

#[derive(Debug, Clone)]
pub enum SettingsIntent {
    SetDefaultAcquisitionLane { lane: AcquisitionLane },
    SetConcurrency { preference: ConcurrencyPreference },
    SetKeepAwake { enabled: bool },
    SetPressQuitTwice { enabled: bool },
    SetAacDecoder { decoder: AacDecoder },
    SetStartupBehavior { behavior: StartupBehavior },
    PinCurrentDefaults,
    Retry,
    Reset,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SettingsOutcome {
    Applied,
    Rejected { error: AppErrorEnvelope },
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ConcurrencySnapshot {
    pub preference: ConcurrencyPreference,
    pub effective: usize,
    pub capabilities: MaxConcurrentJobsCapabilities,
}

#[derive(Debug, Clone, PartialEq)]
pub struct SettingsSnapshot {
    pub revision: u64,
    pub settings: AppSettings,
    pub save_error: Option<AppErrorEnvelope>,
    pub concurrency: ConcurrencySnapshot,
    pub startup_defaults: PinnedDefaults,
    pub(crate) applied_edits: EditStamp,
    pub recovery: Option<SettingsRecovery>,
    pub keep_awake_warning: Option<String>,
}

#[derive(Debug, Clone)]
pub struct SettingsReply {
    pub outcome: SettingsOutcome,
    pub snapshot: SettingsSnapshot,
}

#[derive(Clone)]
pub(crate) struct SettingsRuntime {
    inner: Arc<Inner>,
}

#[derive(Clone)]
pub(crate) struct WeakSettingsRuntime {
    inner: Weak<Inner>,
}

impl WeakSettingsRuntime {
    pub(crate) fn upgrade(&self) -> Option<SettingsRuntime> {
        self.inner.upgrade().map(|inner| SettingsRuntime { inner })
    }
}

pub(crate) struct SettingsRun {
    settings: SettingsRuntime,
    reply: tokio::task::JoinHandle<SettingsReply>,
}

impl SettingsRun {
    pub(crate) async fn finish(self) -> SettingsReply {
        match self.reply.await {
            Ok(reply) => reply,
            Err(error) => SettingsReply {
                outcome: rejected(&AppError::General(format!("Settings work failed: {error}"))),
                snapshot: self.settings.snapshot().await,
            },
        }
    }
}

struct Inner {
    config_dir: PathBuf,
    jobs: ManagedJobRegistry,
    power: PowerManager,
    current: RwLock<Arc<AppSettings>>,
    state: tokio::sync::Mutex<State>,
    turn: Mutex<Option<tokio::sync::oneshot::Receiver<()>>>,
}

enum Change {
    Intent(SettingsIntent),
    IndexerConnection(IndexerConnection),
    Defaults {
        encoder_defaults: Option<EncoderDefaults>,
        output_defaults: Option<OutputDefaults>,
        stamp: EditStamp,
    },
}

#[derive(Clone, Default)]
enum Persistence {
    #[default]
    Saved,
    Unreadable {
        error: AppErrorEnvelope,
    },
    Pending {
        error: Option<AppErrorEnvelope>,
        aside: Aside,
    },
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
enum Aside {
    #[default]
    NotNeeded,
    Needed,
    Kept(String),
}

impl Persistence {
    fn unsaved(&self) -> Self {
        match self {
            Self::Saved | Self::Unreadable { .. } => Self::Pending {
                error: None,
                aside: Aside::NotNeeded,
            },
            Self::Pending { .. } => self.clone(),
        }
    }

    fn error(&self) -> Option<&AppErrorEnvelope> {
        match self {
            Self::Saved => None,
            Self::Unreadable { error } => Some(error),
            Self::Pending { error, .. } => error.as_ref(),
        }
    }

    fn aside(&self) -> Aside {
        match self {
            Self::Saved | Self::Unreadable { .. } => Aside::NotNeeded,
            Self::Pending { aside, .. } => aside.clone(),
        }
    }
}

#[derive(Default)]
struct State {
    source: SaveSource,
    revision: u64,
    accepted: AppSettings,
    persistence: Persistence,
    recovery: Option<SettingsRecovery>,
    applied: EditStamp,
}

impl State {
    fn settle_write(&mut self, aside: Aside, saved: crate::Result<()>) {
        match saved {
            Ok(()) => {
                self.persistence = Persistence::Saved;
                if let Aside::Kept(name) = aside {
                    self.recovery.get_or_insert_default().set_aside_as = Some(name);
                }
            }
            Err(error) => {
                log::warn!("App settings were not saved: {error}");
                self.persistence = Persistence::Pending {
                    error: Some(AppErrorEnvelope::from(&error)),
                    aside,
                };
            }
        }
    }
}

fn startup_defaults(settings: &AppSettings) -> PinnedDefaults {
    match (&settings.startup_behavior, &settings.pinned_defaults) {
        (StartupBehavior::PinnedDefaults, Some(pinned)) => pinned.clone(),
        _ => settings.launch(),
    }
}

pub(super) fn not_read(error: &std::io::Error) -> AppError {
    AppError::General(format!(
        "ABB couldn't read settings.toml, so it kept the file in place and used defaults: {error}"
    ))
}

fn not_kept(error: &std::io::Error) -> AppError {
    AppError::General(format!(
        "ABB couldn't read settings.toml or keep a copy of it, so it won't save over it: {error}"
    ))
}

fn rejected(error: &AppError) -> SettingsOutcome {
    SettingsOutcome::Rejected {
        error: AppErrorEnvelope::from(error),
    }
}

impl SettingsRuntime {
    pub(crate) fn start(
        config_dir: PathBuf,
        power: PowerManager,
    ) -> (Self, ManagedJobRegistry, PinnedDefaults) {
        let loaded = storage::load(&config_dir);
        let mut accepted = loaded.settings;
        let startup = startup_defaults(&accepted);
        accepted.set_launch(startup.clone());
        let jobs: ManagedJobRegistry = Arc::new(match startup.max_concurrent_jobs {
            ConcurrencyPreference::Fixed(value) => JobRegistry::new(value),
            ConcurrencyPreference::Auto => JobRegistry::auto(),
        });
        log::info!(
            "Job registry initialized: max_concurrent = {}",
            jobs.max_concurrent()
        );
        power.set_enabled(accepted.keep_awake_while_working);
        let mut state = State::default();
        let mut reset = loaded.reset;
        if matches!(accepted.startup_behavior, StartupBehavior::PinnedDefaults)
            && accepted.pinned_defaults.is_some()
        {
            reset.retain(|unit| !unit.launch_default());
        }
        let mut recovery = SettingsRecovery {
            reset,
            set_aside_as: None,
        };
        match loaded.issue {
            Some(storage::LoadIssue::CorruptSetAside(Ok(kept))) => recovery.set_aside_as = kept,
            Some(storage::LoadIssue::CorruptSetAside(Err(error))) => {
                state.persistence = Persistence::Pending {
                    error: Some(AppErrorEnvelope::from(&not_kept(&error))),
                    aside: Aside::Needed,
                };
            }
            Some(storage::LoadIssue::ReadFailed(error)) => {
                state.source = SaveSource::Recover(Default::default());
                state.persistence = Persistence::Unreadable {
                    error: AppErrorEnvelope::from(&not_read(&error)),
                };
            }
            None => {}
        }
        state.recovery =
            (!recovery.reset.is_empty() || recovery.set_aside_as.is_some()).then_some(recovery);
        let current = RwLock::new(Arc::new(accepted.clone()));
        state.accepted = accepted;
        let runtime = Self {
            inner: Arc::new(Inner {
                config_dir,
                jobs: Arc::clone(&jobs),
                power,
                current,
                state: tokio::sync::Mutex::new(state),
                turn: Mutex::default(),
            }),
        };
        (runtime, jobs, startup)
    }

    fn current(&self) -> Arc<AppSettings> {
        Arc::clone(
            &self
                .inner
                .current
                .read()
                .unwrap_or_else(PoisonError::into_inner),
        )
    }

    pub(crate) fn aac_decoder(&self) -> AacDecoder {
        self.current().aac_decoder
    }

    pub(crate) fn press_quit_twice(&self) -> bool {
        self.current().press_quit_twice
    }

    pub(crate) fn indexer_connection(&self) -> IndexerConnection {
        self.current().indexer_connection.clone()
    }

    #[cfg(test)]
    pub(crate) fn output_defaults(&self) -> OutputDefaults {
        self.current().output_defaults.clone()
    }

    pub(crate) async fn snapshot(&self) -> SettingsSnapshot {
        self.snapshot_of(&*self.inner.state.lock().await)
    }

    fn snapshot_of(&self, state: &State) -> SettingsSnapshot {
        SettingsSnapshot {
            revision: state.revision,
            settings: state.accepted.clone(),
            save_error: state.persistence.error().cloned(),
            concurrency: ConcurrencySnapshot {
                preference: state.accepted.max_concurrent_jobs,
                effective: self.inner.jobs.max_concurrent(),
                capabilities: JobRegistry::max_concurrent_jobs_capabilities(),
            },
            startup_defaults: startup_defaults(&state.accepted),
            applied_edits: state.applied,
            recovery: state.recovery.clone(),
            keep_awake_warning: self.inner.power.hold_error(),
        }
    }

    pub(crate) async fn bump_and_snapshot(&self) -> SettingsSnapshot {
        let mut state = self.inner.state.lock().await;
        state.revision += 1;
        self.snapshot_of(&state)
    }

    pub(crate) fn downgrade(&self) -> WeakSettingsRuntime {
        WeakSettingsRuntime {
            inner: Arc::downgrade(&self.inner),
        }
    }

    pub(crate) fn begin(
        &self,
        intent: SettingsIntent,
        tasks: &crate::engine_tasks::EngineTasks,
    ) -> SettingsRun {
        self.enqueue(Change::Intent(intent), tasks)
    }

    pub(crate) fn set_indexer_connection(
        &self,
        connection: IndexerConnection,
        tasks: &crate::engine_tasks::EngineTasks,
    ) -> SettingsRun {
        self.enqueue(Change::IndexerConnection(connection), tasks)
    }

    pub(crate) fn remember_defaults(
        &self,
        encoder_defaults: Option<EncoderDefaults>,
        output_defaults: Option<OutputDefaults>,
        stamp: EditStamp,
        tasks: &crate::engine_tasks::EngineTasks,
    ) -> SettingsRun {
        self.enqueue(
            Change::Defaults {
                encoder_defaults,
                output_defaults,
                stamp,
            },
            tasks,
        )
    }

    pub(crate) fn remember_output_after_pause(
        &self,
        output: OutputDefaults,
        stamp: EditStamp,
        latest: LatestEdit,
        tasks: &crate::engine_tasks::EngineTasks,
    ) -> tokio::task::JoinHandle<Option<SettingsReply>> {
        let (done, next) = tokio::sync::oneshot::channel();
        let previous = self
            .inner
            .turn
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .replace(next);
        let settings = self.clone();
        let closing = tasks.clone();
        let deadline = tokio::time::Instant::now() + TEMPLATE_PAUSE;
        tasks.spawn(async move {
            if let Some(previous) = previous {
                #[expect(
                    clippy::let_underscore_must_use,
                    reason = "only the order matters; the previous run replies to its own caller"
                )]
                let _ = previous.await;
            }
            if latest.is_current() {
                #[expect(
                    clippy::let_underscore_must_use,
                    reason = "shutdown ends the pause early and falls through to save the typed template"
                )]
                let _ = closing
                    .until_closing(async move {
                        tokio::time::sleep_until(deadline).await;
                        Ok(())
                    })
                    .await;
            }
            let reply = if latest.is_current() {
                Some(
                    settings
                        .apply_ordered(Change::Defaults {
                            encoder_defaults: None,
                            output_defaults: Some(output),
                            stamp,
                        })
                        .await,
                )
            } else {
                None
            };
            #[expect(
                clippy::let_underscore_must_use,
                reason = "the receiver is gone once nobody waits for completion"
            )]
            let _ = done.send(());
            reply
        })
    }

    fn enqueue(&self, change: Change, tasks: &crate::engine_tasks::EngineTasks) -> SettingsRun {
        let (done, next) = tokio::sync::oneshot::channel();
        let previous = self
            .inner
            .turn
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .replace(next);
        let settings = self.clone();
        let reply = tasks.spawn(async move {
            if let Some(previous) = previous {
                #[expect(
                    clippy::let_underscore_must_use,
                    reason = "only the order matters; the previous run replies to its own caller"
                )]
                let _ = previous.await;
            }
            let reply = settings.apply_ordered(change).await;
            #[expect(
                clippy::let_underscore_must_use,
                reason = "the receiver is gone once nobody waits for completion"
            )]
            let _ = done.send(());
            reply
        });
        SettingsRun {
            settings: self.clone(),
            reply,
        }
    }

    async fn apply_ordered(&self, change: Change) -> SettingsReply {
        let mut state = self.inner.state.lock().await;
        let outcome = match change {
            Change::Intent(intent) => self.apply(&mut state, intent).await,
            Change::Defaults {
                encoder_defaults,
                output_defaults,
                stamp,
            } => {
                if encoder_defaults.is_some() {
                    state.applied.audio = state.applied.audio.max(stamp.audio);
                }
                if output_defaults.is_some() {
                    state.applied.output = state.applied.output.max(stamp.output);
                }
                let units = encoder_defaults
                    .as_ref()
                    .map(|_| SettingsUnit::EncoderDefaults)
                    .into_iter()
                    .chain(
                        output_defaults
                            .as_ref()
                            .map(|_| SettingsUnit::OutputDefaults),
                    )
                    .collect::<Vec<_>>();
                self.accept(&mut state, &units, |settings| {
                    if let Some(encoder_defaults) = encoder_defaults {
                        settings.encoder_defaults = encoder_defaults;
                    }
                    if let Some(output_defaults) = output_defaults {
                        settings.output_defaults = output_defaults;
                    }
                })
                .await
            }
            Change::IndexerConnection(connection) => {
                self.accept(&mut state, &[SettingsUnit::IndexerConnection], |settings| {
                    settings.indexer_connection = connection
                })
                .await
            }
        };
        state.revision += 1;
        SettingsReply {
            outcome,
            snapshot: self.snapshot_of(&state),
        }
    }

    async fn apply(&self, state: &mut State, intent: SettingsIntent) -> SettingsOutcome {
        match intent {
            SettingsIntent::SetDefaultAcquisitionLane { lane } => {
                self.accept(state, &[SettingsUnit::AcquisitionLane], |settings| {
                    settings.default_acquisition_lane = lane
                })
                .await
            }
            SettingsIntent::SetConcurrency { preference } => {
                self.set_concurrency(state, preference).await
            }
            SettingsIntent::SetKeepAwake { enabled } => {
                self.accept(state, &[SettingsUnit::KeepAwake], |settings| {
                    settings.keep_awake_while_working = enabled
                })
                .await
            }
            SettingsIntent::SetPressQuitTwice { enabled } => {
                self.accept(state, &[SettingsUnit::PressQuitTwice], |settings| {
                    settings.press_quit_twice = enabled
                })
                .await
            }
            SettingsIntent::SetAacDecoder { decoder } => {
                self.accept(state, &[SettingsUnit::AacDecoder], |settings| {
                    settings.aac_decoder = decoder
                })
                .await
            }
            SettingsIntent::SetStartupBehavior { behavior } => {
                self.accept(state, &[SettingsUnit::StartupBehavior], |settings| {
                    settings.startup_behavior = behavior
                })
                .await
            }
            SettingsIntent::PinCurrentDefaults => self.pin_current_defaults(state).await,
            SettingsIntent::Retry => {
                if matches!(state.persistence, Persistence::Unreadable { .. }) {
                    let dir = self.inner.config_dir.clone();
                    #[expect(clippy::disallowed_methods, reason = "joined by settings retry")]
                    let result = tokio::task::spawn_blocking(move || storage::reread(&dir))
                        .await
                        .unwrap_or_else(|error| {
                            Err(AppError::General(format!("Settings read failed: {error}")))
                        });
                    state.persistence = match result {
                        Ok(_) => Persistence::Saved,
                        Err(error) => Persistence::Unreadable {
                            error: AppErrorEnvelope::from(&error),
                        },
                    };
                } else {
                    self.write(state).await;
                }
                SettingsOutcome::Applied
            }
            SettingsIntent::Reset => self.reset(state).await,
        }
    }

    async fn accept(
        &self,
        state: &mut State,
        units: &[SettingsUnit],
        change: impl FnOnce(&mut AppSettings),
    ) -> SettingsOutcome {
        match state.accepted.changed(change) {
            Ok(next) => {
                for unit in units {
                    state.source.record(*unit, &state.accepted, &next);
                }
                state.accepted = next;
            }
            Err(error) => return rejected(&error),
        }
        state.recovery = None;
        self.apply_to_runtime(state);
        state.persistence = state.persistence.unsaved();
        self.write(state).await;
        SettingsOutcome::Applied
    }

    async fn write(&self, state: &mut State) {
        if matches!(
            state.persistence,
            Persistence::Saved | Persistence::Unreadable { .. }
        ) {
            return;
        }
        let config_dir = self.inner.config_dir.clone();
        let settings = state.accepted.clone();
        let source = state.source.clone();
        let aside = state.persistence.aside();
        let before = aside.clone();
        #[expect(clippy::disallowed_methods, reason = "joined by write")]
        let (aside, saved) = tokio::task::spawn_blocking(move || {
            let aside = match aside {
                Aside::Needed => match storage::set_aside(&config_dir) {
                    Ok(Some(name)) => Aside::Kept(name),
                    Ok(None) => Aside::NotNeeded,
                    Err(error) => return (Aside::Needed, Err(not_kept(&error))),
                },
                kept @ (Aside::NotNeeded | Aside::Kept(_)) => kept,
            };
            let saved = source
                .target(&config_dir, settings)
                .and_then(|target| storage::save(&config_dir, &target));
            (aside, saved)
        })
        .await
        .unwrap_or_else(|error| {
            (
                before,
                Err(AppError::General(format!("Settings write failed: {error}"))),
            )
        });
        if saved.is_ok() && matches!(state.source, SaveSource::Reset) {
            state.source = SaveSource::Session;
        }
        state.settle_write(aside, saved);
    }

    pub(crate) async fn flush(&self) -> Option<AppErrorEnvelope> {
        let mut state = self.inner.state.lock().await;
        self.write(&mut state).await;
        match &state.persistence {
            Persistence::Saved | Persistence::Unreadable { .. } => None,
            Persistence::Pending { error, .. } => error.clone(),
        }
    }

    fn apply_to_runtime(&self, state: &State) {
        self.inner
            .power
            .set_enabled(state.accepted.keep_awake_while_working);
        *self
            .inner
            .current
            .write()
            .unwrap_or_else(PoisonError::into_inner) = Arc::new(state.accepted.clone());
    }

    async fn set_concurrency(
        &self,
        state: &mut State,
        preference: ConcurrencyPreference,
    ) -> SettingsOutcome {
        if let Err(error) = preference.validate() {
            return rejected(&error);
        }
        let requested = preference.requested_value(JobRegistry::default_max());
        let effective = match self.inner.jobs.update_max_concurrent(requested) {
            Ok(effective) => effective,
            Err(error) => return rejected(&AppError::from(error)),
        };
        let accepted = preference.accepted(effective);
        self.accept(state, &[SettingsUnit::JobLimit], |settings| {
            settings.max_concurrent_jobs = accepted
        })
        .await
    }

    async fn pin_current_defaults(&self, state: &mut State) -> SettingsOutcome {
        let pinned = state.accepted.launch();
        self.accept(state, &[SettingsUnit::PinnedDefaults], |settings| {
            settings.pinned_defaults = Some(pinned)
        })
        .await
    }

    async fn reset(&self, state: &mut State) -> SettingsOutcome {
        if self.inner.jobs.reset_to_auto().is_err() {
            return rejected(&AppError::InvalidInput(
                "Settings can't be reset while exports are running. Try again when they finish."
                    .to_string(),
            ));
        }
        let settings = AppSettings::default();
        *state = State {
            source: match state.source {
                SaveSource::Session => SaveSource::Session,
                SaveSource::Recover(_) | SaveSource::Reset => SaveSource::Reset,
            },
            revision: state.revision,
            accepted: settings,
            persistence: Persistence::Pending {
                error: None,
                aside: state.persistence.aside(),
            },
            recovery: None,
            applied: state.applied,
        };
        self.apply_to_runtime(state);
        self.write(state).await;
        SettingsOutcome::Applied
    }
}

#[cfg(test)]
#[path = "runtime_tests.rs"]
mod tests;
