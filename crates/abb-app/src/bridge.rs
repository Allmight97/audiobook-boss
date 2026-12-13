use std::future::Future;
use std::path::PathBuf;
use std::sync::{Arc, Mutex, PoisonError};
use std::time::Duration;

use abb_engine::app_settings::{SettingsIntent, SettingsSnapshot};
use abb_engine::session::{SessionIntent, SessionRun, SessionUpdate};
use abb_engine::work_runtime::{OperationId, OperationSnapshot, WorkOperationsSnapshot};
use abb_engine::{
    AppError, AppErrorEnvelope, Engine, EngineConfig, EngineEvent, EngineSettingsRun, EventSink,
    QuitConsent, QuitPress, RunningWork, ShutdownOutcome,
};
use tokio::runtime::Runtime;
use tokio::sync::mpsc::{unbounded_channel, UnboundedReceiver, UnboundedSender};
use tokio::sync::Notify;
use tokio::task::JoinHandle;

pub struct ChannelEventSink {
    sender: UnboundedSender<EngineEvent>,
    wake: Arc<Notify>,
}

impl EventSink for ChannelEventSink {
    fn emit(&self, event: EngineEvent) {
        if self.sender.send(event).is_err() {
            log::debug!("An engine event arrived after the window closed");
            return;
        }
        self.wake.notify_one();
    }
}

pub struct EngineBridge {
    runtime: Runtime,
    engine: Engine,
    events: Mutex<UnboundedReceiver<EngineEvent>>,
    wake: Arc<Notify>,
}

pub struct BridgeConfig {
    pub cache_dir: PathBuf,
    pub config_dir: PathBuf,
    pub app_identifier: String,
}

impl EngineBridge {
    pub fn start(config: BridgeConfig) -> abb_engine::Result<Self> {
        let runtime = Runtime::new().map_err(|error| {
            AppError::General(format!("The engine runtime did not start: {error}"))
        })?;
        let (sender, receiver) = unbounded_channel();
        let wake = Arc::new(Notify::new());
        let sink = ChannelEventSink {
            sender,
            wake: Arc::clone(&wake),
        };
        let engine = {
            let _entered = runtime.enter();
            Engine::start(EngineConfig {
                cache_dir: config.cache_dir,
                config_dir: config.config_dir,
                app_identifier: config.app_identifier,
                events: Arc::new(sink),
            })?
        };
        Ok(Self {
            runtime,
            engine,
            events: Mutex::new(receiver),
            wake,
        })
    }

    pub fn enter(&self) -> tokio::runtime::EnterGuard<'_> {
        self.runtime.enter()
    }

    pub fn begin_session(&self, intent: SessionIntent) -> SessionRun {
        let _entered = self.runtime.enter();
        self.engine.session_begin(intent)
    }

    pub fn begin_settings(&self, intent: SettingsIntent) -> EngineSettingsRun {
        let _entered = self.runtime.enter();
        self.engine.settings_begin(intent)
    }

    pub fn spawn<F>(&self, work: F) -> JoinHandle<F::Output>
    where
        F: Future + Send + 'static,
        F::Output: Send + 'static,
    {
        self.runtime.spawn(work)
    }

    pub fn next_event(&self) -> Option<EngineEvent> {
        self.events
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .try_recv()
            .ok()
    }

    pub async fn events_waiting(&self) {
        self.wake.notified().await;
    }

    pub fn session_snapshot(&self) -> SessionUpdate {
        let _entered = self.runtime.enter();
        self.engine.session_snapshot()
    }

    pub fn settings_snapshot(&self) -> SettingsSnapshot {
        self.runtime.block_on(self.engine.settings_snapshot())
    }

    pub fn list_work_operations(&self) -> WorkOperationsSnapshot {
        self.engine.list_work_operations()
    }

    pub fn cancel_work_operation(
        &self,
        operation_id: OperationId,
        child_job_id: Option<String>,
    ) -> abb_engine::Result<OperationSnapshot> {
        let _entered = self.runtime.enter();
        self.engine
            .cancel_work_operation(operation_id, child_job_id)
    }

    pub fn cover_by_address(
        &self,
        address: String,
    ) -> JoinHandle<abb_engine::Result<Option<Arc<[u8]>>>> {
        let engine = self.engine.clone();
        self.runtime
            .spawn(async move { engine.cover_by_address(&address).await })
    }

    pub fn open_audio_files(&self, paths: Vec<PathBuf>) -> JoinHandle<abb_engine::Result<()>> {
        let engine = self.engine.clone();
        self.runtime
            .spawn(async move { engine.open_audio_files(paths).await })
    }

    pub fn quit_pressed(&self) -> QuitPress {
        let _entered = self.runtime.enter();
        self.engine.quit_pressed()
    }

    pub fn close_for_quit(&self, consent: &QuitConsent) -> Result<(), RunningWork> {
        let _entered = self.runtime.enter();
        self.engine.close_for_quit(consent)
    }

    pub fn shutdown(&self) -> impl Future<Output = ShutdownOutcome> + use<> {
        let engine = self.engine.clone();
        let shutdown = self.runtime.spawn(async move { engine.shutdown().await });
        async move {
            shutdown.await.unwrap_or_else(|error| {
                log::error!("Engine shutdown failed: {error}");
                ShutdownOutcome::SettingsUnsaved {
                    error: AppErrorEnvelope::from(AppError::General(format!(
                        "Engine shutdown failed: {error}"
                    ))),
                }
            })
        }
    }

    pub fn shutdown_within(&self, wait: Duration) -> Option<ShutdownOutcome> {
        self.runtime
            .block_on(async { tokio::time::timeout(wait, self.engine.shutdown()).await })
            .ok()
    }
}

#[cfg(test)]
impl EngineBridge {
    pub(crate) fn block_on<F: Future>(&self, work: F) -> F::Output {
        self.runtime.block_on(work)
    }

    pub(crate) fn accepts_work(&self) -> bool {
        self.runtime
            .block_on(self.engine.open_audio_files(Vec::new()))
            .is_ok()
    }

    pub(crate) fn wait_until_settled(&self) {
        self.runtime.block_on(self.engine.wait_until_settled());
    }
}

#[cfg(test)]
#[path = "bridge_tests.rs"]
mod tests;
