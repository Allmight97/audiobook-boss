use std::collections::HashMap;
use std::future::Future;
use std::path::PathBuf;
use std::pin::Pin;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant};

use crate::remote_source::progress::AcquisitionProgress as CoreAcquisitionProgress;
use tokio::task::AbortHandle;

use crate::engine_tasks::EngineTasks;
use crate::host::{EngineEvent, Host};
use crate::remote_source::scoped_output::purge_with_retries;
use crate::remote_source::staging::RemoteSourceStaging;
use crate::remote_source::types;
use crate::{AppError, Result};

use super::job_state::{AcquisitionOutcome, Registered};
use super::RemoteSourceRuntime;

const PROGRESS_EVENT_INTERVAL: Duration = Duration::from_millis(100);

pub(crate) struct AcquireRequest {
    pub(crate) runtime: RemoteSourceRuntime,
    pub(crate) work: types::AcquisitionWork,
    pub(crate) job_id: String,
    pub(crate) job_dir: PathBuf,
}

pub(crate) type AcquireTitles = Arc<
    dyn Fn(AcquireRequest) -> Pin<Box<dyn Future<Output = Result<AcquisitionOutcome>> + Send>>
        + Send
        + Sync,
>;

pub(super) fn audible_acquire() -> AcquireTitles {
    Arc::new(|request| {
        Box::pin(async move {
            let AcquireRequest {
                runtime,
                work,
                job_id,
                job_dir,
            } = request;
            let lifecycle = &runtime.inner.lifecycle;
            let auth = match runtime
                .vault_blocking(|runtime| {
                    super::providers::audible::AudibleProvider::stored_auth(
                        runtime.inner.vault.as_ref(),
                    )
                })
                .await
            {
                Ok(auth) => auth,
                Err(error @ AppError::InvalidInput(_)) => {
                    return Ok(AcquisitionOutcome::failed(
                        types::RemoteAcquisitionFailureKind::AuthRequired,
                        error.to_string(),
                    ));
                }
                Err(error) => return Err(error),
            };
            let mut outcome = super::providers::audible::AudibleProvider::acquire(
                auth.clone(),
                &work,
                &job_id,
                &job_dir,
                &runtime.inner.tasks,
                |progress| {
                    lifecycle.update_job_progress(&job_id, progress);
                },
                || lifecycle.job_is_cancelled(&job_id),
            )
            .await?;
            persist_acquisition_auth_rejection(&runtime, auth, &mut outcome).await;
            Ok(outcome)
        })
    })
}

async fn persist_acquisition_auth_rejection(
    runtime: &RemoteSourceRuntime,
    refused: super::providers::audible::Auth,
    outcome: &mut AcquisitionOutcome,
) {
    if !outcome.has_auth_required() {
        return;
    }
    if let Err(error) = runtime.persist_audible_sign_in_rejection(refused).await {
        outcome.push_diagnostic(types::RemoteSourceDiagnostic {
            kind: types::RemoteAcquisitionFailureKind::ProviderPrivateProtocolFailed,
            title_id: None,
            message: format!("Could not save Audible sign-in status: {error}"),
        });
    }
}

async fn purge_cancelled_session(staging: &RemoteSourceStaging, job_id: &str) {
    if let Err(error) = purge_with_retries(|| staging.purge_session(job_id)).await {
        log::warn!(
            "remote_source acquisition job_id={} cancelled_session_cleanup_failed={}",
            job_id,
            error
        );
    }
}

pub(super) struct Job {
    pub(super) state: Registered,
    task: Option<AbortHandle>,
    sent_at: Option<Instant>,
}

impl From<Registered> for Job {
    fn from(state: Registered) -> Self {
        Self {
            state,
            task: None,
            sent_at: None,
        }
    }
}

impl Job {
    fn abort(&mut self, job_id: &str) {
        if let Some(handle) = self.task.take() {
            handle.abort();
            log::info!(
                "remote_source acquisition job_id={} task_aborted=true",
                job_id
            );
        }
    }
}

pub(super) struct RemoteAcquisitionLifecycle {
    pub(super) staging: RemoteSourceStaging,
    pub(super) jobs: Mutex<HashMap<String, Job>>,
    host: Host,
    ui: std::sync::Arc<Mutex<super::ui::UiState>>,
    acquire: AcquireTitles,
}

impl RemoteAcquisitionLifecycle {
    fn locked_jobs(&self) -> MutexGuard<'_, HashMap<String, Job>> {
        self.jobs.lock().unwrap_or_else(PoisonError::into_inner)
    }

    pub(super) fn new(
        staging: RemoteSourceStaging,
        host: Host,
        ui: std::sync::Arc<Mutex<super::ui::UiState>>,
        acquire: AcquireTitles,
    ) -> Self {
        Self {
            staging,
            jobs: Mutex::new(HashMap::new()),
            host,
            ui,
            acquire,
        }
    }

    fn publish(&self, job_id: &str) {
        let update = {
            let mut ui = self.ui.lock().unwrap_or_else(PoisonError::into_inner);
            let snapshot = {
                let mut jobs = self.locked_jobs();
                let Some(job) = jobs.get_mut(job_id) else {
                    return;
                };
                job.sent_at = Some(Instant::now());
                job.state.snapshot()
            };
            ui.acquisition_changed(snapshot)
        };
        self.host.emit(EngineEvent::Session(update));
    }

    pub(super) fn cleanup_abandoned_sessions(&self) -> Result<()> {
        self.staging.cleanup_abandoned_sessions()
    }

    pub(super) fn clear_jobs(&self) {
        self.locked_jobs().clear();
    }

    pub(super) fn cleanup_logout_sessions_without_handoff(&self) -> Result<()> {
        let mut job_ids = self
            .locked_jobs()
            .iter()
            .filter(|(_, job)| !job.state.holds_staged_files())
            .map(|(job_id, _)| job_id.clone())
            .collect::<Vec<_>>();
        job_ids.sort();

        let mut last_error = None;
        for job_id in job_ids {
            if let Err(error) = self.staging.purge_session(&job_id) {
                log::warn!(
                    "remote_source logout cleanup failed job_id={} error={}",
                    job_id,
                    error
                );
                last_error = Some(error);
            }
        }

        if let Some(error) = last_error {
            return Err(error);
        }

        Ok(())
    }

    pub(super) async fn start_acquisition(
        &self,
        runtime: RemoteSourceRuntime,
        work: types::AcquisitionWork,
    ) -> Result<()> {
        if let types::AcquisitionWork::Titles(plan) = &work {
            if plan.selections.is_empty() {
                return Err(AppError::InvalidInput(
                    "Select at least one remote title to acquire.".to_string(),
                ));
            }
        }
        let tasks = runtime.inner.tasks.clone();
        let job_id = tasks.admit(|| self.register_acquisition(runtime, work))??;
        self.publish(&job_id);
        Ok(())
    }

    fn register_acquisition(
        &self,
        runtime: RemoteSourceRuntime,
        work: types::AcquisitionWork,
    ) -> Result<String> {
        let mut jobs = self.locked_jobs();
        if jobs.values().any(|job| !job.state.is_done()) {
            return Err(AppError::InvalidInput(
                "An Audible acquisition is still running or handing off its files.".into(),
            ));
        }
        let job_id = uuid::Uuid::new_v4().to_string();
        let mut job = Job::from(Registered::new(&job_id, &work));
        let spawned_job_id = job_id.clone();
        let tasks = runtime.inner.tasks.clone();
        let abort_handle = tasks
            .spawn(async move {
                runtime
                    .inner
                    .lifecycle
                    .run_acquisition_job(runtime.clone(), work, spawned_job_id)
                    .await;
            })
            .abort_handle();
        job.task = Some(abort_handle);
        jobs.insert(job_id.clone(), job);
        Ok(job_id)
    }

    async fn run_acquisition_job(
        &self,
        runtime: RemoteSourceRuntime,
        work: types::AcquisitionWork,
        job_id: String,
    ) {
        let _active_work = runtime.inner.power.begin();
        let dir_runtime = runtime.clone();
        let dir_job_id = job_id.clone();
        let job_dir_result = runtime
            .inner
            .tasks
            .spawn_blocking(move || {
                let lifecycle = &dir_runtime.inner.lifecycle;
                if lifecycle.job_should_abort_staging(&dir_job_id, &dir_runtime.inner.tasks) {
                    return Err(AppError::Cancellation(
                        "Remote acquisition was cancelled.".to_string(),
                    ));
                }
                let dir = lifecycle.staging.create_job_dir(&dir_job_id)?;
                if lifecycle.job_should_abort_staging(&dir_job_id, &dir_runtime.inner.tasks) {
                    if let Err(error) = lifecycle.staging.purge_session(&dir_job_id) {
                        log::warn!(
                            "remote_source acquisition job_id={} cancelled_dir_cleanup_failed={}",
                            dir_job_id,
                            error
                        );
                    }
                    return Err(AppError::Cancellation(
                        "Remote acquisition was cancelled.".to_string(),
                    ));
                }
                Ok(dir)
            })
            .await
            .map_err(|error| AppError::General(format!("Staging task failed: {error}")))
            .and_then(|res| res);
        let job_dir = match job_dir_result {
            Ok(dir) => dir,
            Err(error) => {
                self.remove_acquisition_task(&job_id);
                if self.job_is_cancelled(&job_id) || matches!(error, AppError::Cancellation(_)) {
                    self.finish_cancelled(&job_id).await;
                } else {
                    self.apply_outcome(
                        &job_id,
                        AcquisitionOutcome::failed(
                            types::RemoteAcquisitionFailureKind::MaterializationFailed,
                            error.to_string(),
                        ),
                    );
                }
                return;
            }
        };
        let result = (self.acquire)(AcquireRequest {
            runtime: runtime.clone(),
            work,
            job_id: job_id.clone(),
            job_dir,
        })
        .await;

        self.remove_acquisition_task(&job_id);

        match result {
            Ok(_) if self.job_is_cancelled(&job_id) => {
                self.finish_cancelled(&job_id).await;
                log::info!(
                    "remote_source acquisition job_id={} status=cancelled_preserved",
                    job_id
                );
            }
            Ok(outcome @ AcquisitionOutcome::Failed { .. }) => {
                purge_cancelled_session(&self.staging, &job_id).await;
                self.apply_outcome(&job_id, outcome);
            }
            Ok(outcome) => {
                self.apply_outcome(&job_id, outcome);
                self.hand_off(&runtime, &job_id).await;
            }
            Err(AppError::Cancellation(_)) => {
                self.finish_cancelled(&job_id).await;
                log::info!(
                    "remote_source acquisition job_id={} status=cancelled",
                    job_id
                );
            }
            Err(_error) if self.job_is_cancelled(&job_id) => {
                self.finish_cancelled(&job_id).await;
                log::info!(
                    "remote_source acquisition job_id={} status=cancelled provider_error_suppressed=true",
                    job_id
                );
            }
            Err(error) => {
                purge_cancelled_session(&self.staging, &job_id).await;
                self.apply_outcome(
                    &job_id,
                    AcquisitionOutcome::failed(
                        types::RemoteAcquisitionFailureKind::ProviderPrivateProtocolFailed,
                        error.to_string(),
                    ),
                );
            }
        }
    }

    pub(super) async fn hand_off(&self, runtime: &RemoteSourceRuntime, job_id: &str) {
        let Some(handoff) = runtime.inner.handoff.get() else {
            return;
        };
        let Some(job) = self
            .locked_jobs()
            .get(job_id)
            .and_then(|job| job.state.job_for_handoff())
        else {
            return;
        };
        let result = handoff(job).await;
        let (updated, purge_after) = self
            .locked_jobs()
            .get_mut(job_id)
            .map(|job| {
                let done = job.state.handoff_done(result);
                (done, done && job.state.purge_pending())
            })
            .unwrap_or((false, false));
        if updated {
            self.publish(job_id);
        }
        if purge_after {
            self.locked_jobs().remove(job_id);
        }
    }

    pub(super) fn update_job_progress(&self, job_id: &str, progress: CoreAcquisitionProgress) {
        let changed = self.locked_jobs().get_mut(job_id).is_some_and(|job| {
            job.state.show_progress(progress).is_some_and(|new_stage| {
                new_stage
                    || job
                        .sent_at
                        .is_none_or(|at| at.elapsed() >= PROGRESS_EVENT_INTERVAL)
            })
        });
        if changed {
            self.publish(job_id);
        }
    }

    pub(super) fn apply_outcome(&self, job_id: &str, outcome: AcquisitionOutcome) {
        self.change_job(job_id, |job| job.finish(outcome));
    }

    async fn finish_cancelled(&self, job_id: &str) {
        purge_cancelled_session(&self.staging, job_id).await;
        self.change_job(job_id, Registered::cancel);
    }

    fn change_job(&self, job_id: &str, change: impl FnOnce(&mut Registered) -> bool) {
        let changed = self
            .locked_jobs()
            .get_mut(job_id)
            .is_some_and(|job| change(&mut job.state));
        if changed {
            self.publish(job_id);
        }
    }

    fn job_is_cancelled(&self, job_id: &str) -> bool {
        self.locked_jobs()
            .get(job_id)
            .is_some_and(|job| job.state.is_cancelled())
    }

    fn job_should_abort_staging(&self, job_id: &str, tasks: &EngineTasks) -> bool {
        tasks.is_closed()
            || self
                .locked_jobs()
                .get(job_id)
                .is_none_or(|job| job.state.is_cancelled())
    }

    fn remove_acquisition_task(&self, job_id: &str) {
        if let Some(job) = self.locked_jobs().get_mut(job_id) {
            job.task = None;
        }
    }

    pub(super) fn running_acquisitions(&self) -> Vec<String> {
        self.locked_jobs()
            .iter()
            .filter(|(_, job)| job.state.is_running())
            .map(|(job_id, _)| job_id.clone())
            .collect()
    }

    pub(super) fn abort_all_acquisition_tasks(&self) {
        for (job_id, job) in self.locked_jobs().iter_mut() {
            job.abort(job_id);
        }
    }

    fn cancel_acquisition(
        &self,
        tasks: &EngineTasks,
        job_id: &str,
    ) -> Result<types::AcquisitionSnapshot> {
        let cancelled = {
            let mut jobs = self.locked_jobs();
            let job = jobs.get_mut(job_id).ok_or_else(|| {
                AppError::InvalidInput("Remote acquisition job was not found.".to_string())
            })?;
            if !job.state.cancel() {
                return Ok(job.state.snapshot());
            }
            job.abort(job_id);
            job.state.snapshot()
        };
        let (staging, job_id_owned) = (self.staging.clone(), job_id.to_string());
        tasks.spawn(async move { purge_cancelled_session(&staging, &job_id_owned).await });
        self.publish(job_id);
        Ok(cancelled)
    }

    fn purge_session(&self, job_id: &str) -> Result<()> {
        if let Some(job) = self.locked_jobs().get_mut(job_id) {
            job.abort(job_id);
        }
        self.staging.purge_session(job_id)?;
        let mut jobs = self.locked_jobs();
        if let Some(job) = jobs.get_mut(job_id) {
            if job.state.awaits_handoff() {
                job.state.request_purge();
            } else {
                jobs.remove(job_id);
            }
        }
        Ok(())
    }
}

impl RemoteSourceRuntime {
    pub(crate) fn cancel_acquisition(&self, job_id: &str) -> Result<super::AcquisitionSnapshot> {
        self.inner
            .lifecycle
            .cancel_acquisition(&self.inner.tasks, job_id)
    }

    pub(crate) fn purge_session(&self, job_id: &str) -> Result<()> {
        self.inner.lifecycle.purge_session(job_id)
    }
}

#[cfg(test)]
#[path = "session_lifecycle_tests.rs"]
mod tests;
