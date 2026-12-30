use std::path::PathBuf;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError, Weak};

use tokio::sync::oneshot;

use super::core::{rejected, Call, Change, SettingsCore, View};
use super::edit_stamp::TEMPLATE_PAUSE;
use super::{
    storage, AppSettings, ConcurrencyPreference, EditStamp, EncoderDefaults, IndexerConnection,
    LatestEdit, OutputDefaults, PinnedDefaults, SettingsRecovery, StartupBehavior,
};
use crate::engine_tasks::EngineTasks;
use crate::remote_source::ProviderId;
use crate::ManagedJobRegistry;
use crate::{AppError, AppErrorEnvelope};
use abb_media_pipeline::audio::AacDecoder;
use abb_media_pipeline::power::PowerManager;
use abb_media_pipeline::processing::{JobRegistry, MaxConcurrentJobsCapabilities};

#[derive(Debug, Clone)]
pub enum SettingsIntent {
    SetDefaultAcquisitionLane { lane: ProviderId },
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
pub enum SettingsStatus {
    Current,
    ReadFailed(AppErrorEnvelope),
    SaveFailed(AppErrorEnvelope),
    Recovered,
}

#[derive(Debug, Clone, PartialEq)]
pub struct SettingsSnapshot {
    pub revision: u64,
    pub settings: AppSettings,
    pub status: SettingsStatus,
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
    live: Mutex<Live>,
    writer: Arc<tokio::sync::Mutex<()>>,
}

struct Live {
    core: SettingsCore,
    typing_reply: Option<oneshot::Sender<Call>>,
}

impl Live {
    fn typing_settled(&mut self, typed: Option<Call>) {
        let reply = self.typing_reply.take();
        if let (Some(reply), Some(call)) = (reply, typed) {
            let _unheard = reply.send(call);
        }
    }
}

pub(super) fn not_read(error: &std::io::Error) -> AppError {
    AppError::General(format!(
        "ABB couldn't read settings.toml. Your file is unchanged. Check access and try again. {error}"
    ))
}

pub(super) fn not_kept(error: &std::io::Error) -> AppError {
    AppError::General(format!(
        "ABB couldn't read settings.toml or keep a copy of it, so it won't save over it: {error}"
    ))
}

impl SettingsRuntime {
    pub(crate) fn start(
        config_dir: PathBuf,
        power: PowerManager,
    ) -> (Self, ManagedJobRegistry, PinnedDefaults) {
        let core = SettingsCore::new(storage::load(&config_dir));
        let startup = core.accepted.launch();
        let jobs: ManagedJobRegistry = Arc::new(match startup.max_concurrent_jobs {
            ConcurrencyPreference::Fixed(value) => JobRegistry::new(value),
            ConcurrencyPreference::Auto => JobRegistry::auto(),
        });
        log::info!(
            "Job registry initialized: max_concurrent = {}",
            jobs.max_concurrent()
        );
        power.set_enabled(core.accepted.keep_awake_while_working);
        let runtime = Self {
            inner: Arc::new(Inner {
                config_dir,
                jobs: Arc::clone(&jobs),
                power,
                live: Mutex::new(Live {
                    core,
                    typing_reply: None,
                }),
                writer: Arc::default(),
            }),
        };
        (runtime, jobs, startup)
    }

    fn live(&self) -> MutexGuard<'_, Live> {
        self.inner
            .live
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
    }

    fn current(&self) -> Arc<AppSettings> {
        Arc::clone(&self.live().core.accepted)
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
        let view = self.live().core.view(&self.inner.jobs);
        self.snapshot_of(view)
    }

    fn snapshot_of(&self, view: View) -> SettingsSnapshot {
        SettingsSnapshot {
            revision: view.revision,
            settings: (*view.settings).clone(),
            status: view.status,
            concurrency: ConcurrencySnapshot {
                preference: view.settings.max_concurrent_jobs,
                effective: view.effective,
                capabilities: JobRegistry::max_concurrent_jobs_capabilities(),
            },
            startup_defaults: view.settings.startup_defaults(),
            applied_edits: view.applied,
            recovery: view.recovery,
            keep_awake_warning: self.inner.power.hold_error(),
        }
    }

    pub(crate) async fn bump_and_snapshot(&self) -> SettingsSnapshot {
        let view = {
            let mut live = self.live();
            live.core.bump();
            live.core.view(&self.inner.jobs)
        };
        self.snapshot_of(view)
    }

    pub(crate) fn downgrade(&self) -> WeakSettingsRuntime {
        WeakSettingsRuntime {
            inner: Arc::downgrade(&self.inner),
        }
    }

    pub(crate) fn begin(&self, intent: SettingsIntent, tasks: &EngineTasks) -> SettingsRun {
        self.call(Change::Intent(intent), tasks)
    }

    pub(crate) fn set_indexer_connection(
        &self,
        connection: IndexerConnection,
        tasks: &EngineTasks,
    ) -> SettingsRun {
        self.call(Change::IndexerConnection(connection), tasks)
    }

    pub(crate) fn remember_defaults(
        &self,
        encoder_defaults: Option<EncoderDefaults>,
        output_defaults: Option<OutputDefaults>,
        stamp: EditStamp,
        tasks: &EngineTasks,
    ) -> SettingsRun {
        self.call(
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
        tasks: &EngineTasks,
    ) -> tokio::task::JoinHandle<Option<SettingsReply>> {
        let deadline = tokio::time::Instant::now() + TEMPLATE_PAUSE;
        let (reply, mut settled) = oneshot::channel();
        {
            let mut live = self.live();
            live.core.type_output(output, stamp, latest.clone());
            live.typing_reply = Some(reply);
        }
        let settings = self.clone();
        let closing = tasks.clone();
        tasks.spawn(async move {
            let pause = closing.until_closing(async move {
                tokio::time::sleep_until(deadline).await;
                Ok(())
            });
            let call = tokio::select! {
                call = &mut settled => call.ok(),
                _ended = pause => {
                    settings.end_pause(&latest);
                    settled.await.ok()
                }
            }?;
            Some(settings.settle(call).await)
        })
    }

    fn end_pause(&self, latest: &LatestEdit) {
        let mut live = self.live();
        if live.core.is_typing(latest) {
            let typed = live.core.settle_typing(&self.inner.jobs);
            live.typing_settled(typed);
        }
    }

    fn call(&self, change: Change, tasks: &EngineTasks) -> SettingsRun {
        let call = {
            let mut live = self.live();
            let turn = live.core.call(change, &self.inner.jobs);
            live.typing_settled(turn.typed);
            turn.call
        };
        let settings = self.clone();
        SettingsRun {
            settings: self.clone(),
            reply: tasks.spawn(async move { settings.settle(call).await }),
        }
    }

    async fn settle(&self, call: Call) -> SettingsReply {
        let turn = Arc::clone(&self.inner.writer).lock_owned().await;
        if call.changed {
            let keep_awake = self.current().keep_awake_while_working;
            self.inner.power.set_enabled(keep_awake);
        }
        self.write(turn, call.ticket).await;
        let view = self.live().core.settled_view(&call, &self.inner.jobs);
        SettingsReply {
            outcome: call.outcome,
            snapshot: self.snapshot_of(view),
        }
    }

    async fn write(&self, turn: tokio::sync::OwnedMutexGuard<()>, ticket: u64) {
        let Some(work) = self.live().core.next_work(ticket) else {
            return;
        };
        let settings = self.clone();
        let attempt = work.clone();
        #[expect(clippy::disallowed_methods, reason = "joined by write")]
        let written = tokio::task::spawn_blocking(move || {
            let _turn = turn;
            let done = attempt.run(&settings.inner.config_dir);
            settings.live().core.finish(&attempt, done);
        })
        .await;
        if let Err(error) = written {
            let done = work.failed(AppError::General(format!("Settings work failed: {error}")));
            self.live().core.finish(&work, done);
        }
    }

    pub(crate) async fn flush(&self) -> Option<AppErrorEnvelope> {
        let ticket = {
            let mut live = self.live();
            let (typed, ticket) = live.core.begin_flush(&self.inner.jobs);
            live.typing_settled(typed);
            ticket
        };
        let turn = Arc::clone(&self.inner.writer).lock_owned().await;
        self.write(turn, ticket).await;
        self.live().core.unsaved_error()
    }
}

#[cfg(test)]
#[path = "runtime_tests.rs"]
mod tests;
