use super::operations::{CancelTokens, Live, Operations};
use super::snapshot::{new_metadata_save_snapshot, new_processing_snapshot};
use super::state::WorkRuntimeState;
use super::types::{
    ActiveStatus, FinishedStatus, OperationId, OperationSnapshot, OperationState,
    SubmitProcessingOperationRequest, WorkSubmissionAccepted,
};
use crate::host::{EngineEvent, Host};
use crate::{AppError, Result};
use abb_media_pipeline::processing::run::{
    preflight_title_outputs, process_inspected_with_options, ExportPlan, ExportTitle,
    ProcessingRoots, ProcessingRun, RunMode,
};
use abb_media_pipeline::processing::ProgressEventListener;
use abb_media_pipeline::processing::TitleOutput;
use abb_media_pipeline::processing::{OperationResultSummary, ProcessResultStatus, ProgressEvent};
use std::collections::HashSet;
use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError, Weak};
use tokio_util::sync::CancellationToken;

#[derive(Clone)]
pub struct WorkRuntime {
    inner: Arc<WorkRuntimeInner>,
}

pub(crate) type OnFinished = Box<dyn FnOnce(OperationSnapshot) + Send>;

struct WorkRuntimeInner {
    operations: Mutex<Operations>,
    tasks: crate::engine_tasks::EngineTasks,
    changes: tokio::sync::watch::Sender<u64>,
    sequence: AtomicU64,
}

impl WorkRuntime {
    pub(crate) fn new(tasks: crate::engine_tasks::EngineTasks) -> Self {
        Self {
            inner: Arc::new(WorkRuntimeInner {
                tasks,
                operations: Mutex::new(Operations::new()),
                changes: tokio::sync::watch::channel(0).0,
                sequence: AtomicU64::new(1),
            }),
        }
    }
}

impl WorkRuntime {
    pub(crate) fn follow_concurrency_lock(
        &self,
        host: &Host,
        registry: &crate::ManagedJobRegistry,
    ) {
        let runtime = Arc::downgrade(&self.inner);
        let observed = Arc::downgrade(registry);
        let host = host.clone();
        registry.observe_concurrency_lock(Arc::new(move || {
            if let (Some(inner), Some(registry)) = (runtime.upgrade(), observed.upgrade()) {
                WorkRuntime { inner }.publish_concurrency_lock(&host, &registry);
            }
        }));
        self.operations()
            .state
            .set_concurrency_locked(registry.concurrency_locked());
    }

    fn publish_concurrency_lock(&self, host: &Host, registry: &crate::ManagedJobRegistry) {
        let update = self
            .operations()
            .state
            .set_concurrency_locked(registry.concurrency_locked());
        if let Some(update) = update {
            host.emit(EngineEvent::WorkOperations(update));
        }
    }

    pub(crate) async fn submit_processing_operation(
        &self,
        host: Host,
        registry: crate::ManagedJobRegistry,
        roots: ProcessingRoots,
        request: SubmitProcessingOperationRequest,
        on_finished: Option<OnFinished>,
        inspected: ExportPlan,
    ) -> Result<WorkSubmissionAccepted> {
        if request.title.trim().is_empty() {
            return Err(AppError::InvalidInput(
                "Processing operations need a title naming their books.".into(),
            ));
        }
        let titles =
            preflight_title_outputs(&request.payload, request.metadata.as_ref(), &inspected)?;
        let raw_sources = collect_raw_source_paths(&request.payload);
        let sources = self
            .inner
            .tasks
            .spawn_blocking(move || canonicalize_source_paths(raw_sources))
            .await
            .map_err(|error| {
                AppError::General(format!("Source path preparation failed: {error}"))
            })?;
        let (accepted, update) = self.inner.tasks.admit(|| {
            self.register_processing_operation(
                host.clone(),
                registry,
                roots,
                request,
                (titles, inspected, sources),
                on_finished,
            )
        })??;
        log_work_operation(WorkOperationLogEvent::Accepted, &accepted.snapshot);
        self.emit_update(&host, update);
        Ok(accepted)
    }

    fn register_processing_operation(
        &self,
        host: Host,
        registry: crate::ManagedJobRegistry,
        roots: ProcessingRoots,
        request: SubmitProcessingOperationRequest,
        planned: (Vec<Arc<TitleOutput>>, ExportPlan, Vec<Vec<PathBuf>>),
        on_finished: Option<OnFinished>,
    ) -> Result<(WorkSubmissionAccepted, super::WorkOperationsUpdate)> {
        let (titles, inspected, sources) = planned;
        let active_run = registry.hold_run();
        let operation_id = request.operation_id.clone();
        let sequence = self.inner.sequence.fetch_add(1, Ordering::SeqCst);
        let snapshot = build_processing_snapshot(&request, sequence);
        let cancel_tokens = CancelTokens::per_title(request.payload.titles.len());
        let export_titles: Vec<ExportTitle> = cancel_tokens
            .titles()
            .into_iter()
            .zip(&titles)
            .map(|(cancel, output)| ExportTitle {
                cancel,
                output: Arc::clone(output),
            })
            .collect();
        let title_cancels = cancel_tokens.titles();
        let live = Live {
            titles: cancel_tokens,
            sources,
        };
        let (snapshot, update) = {
            let mut ops = self.operations();
            let snapshot = ops.accept(snapshot, live);
            let update = ops.state.publish(snapshot.clone());
            (snapshot, update)
        };

        for (index, title) in titles.iter().enumerate() {
            title.on_change(self.output_listener(&host, &operation_id, index));
        }

        let runtime = self.clone();
        let operation_id_for_task = operation_id.clone();
        let progress_runtime = runtime.clone();
        let progress_operation_id = operation_id_for_task.clone();
        let progress_host = host.clone();
        let run_titles = titles.clone();
        let listener: ProgressEventListener = Arc::new(move |event: &ProgressEvent| {
            progress_runtime.apply_progress_and_emit(&progress_host, &progress_operation_id, event);
        });
        let active_run = Arc::new(active_run);
        #[expect(clippy::disallowed_methods, reason = "joined by end_export")]
        let work = tokio::task::spawn({
            let runtime = runtime.clone();
            let host = host.clone();
            let operation_id = operation_id_for_task.clone();
            let active_run = Arc::clone(&active_run);
            async move {
                runtime.mark_running_and_emit(&host, &operation_id);
                process_inspected_with_options(
                    &active_run,
                    host.power(),
                    registry,
                    roots,
                    request.payload,
                    ProcessingRun {
                        operation_id: operation_id.to_string(),
                        listener,
                        mode: RunMode::Export {
                            plan: inspected,
                            titles: export_titles,
                        },
                    },
                )
                .await
            }
        });
        let end = ExportEnd {
            host,
            operation_id: operation_id_for_task,
            titles: run_titles,
            title_cancels,
            on_finished,
        };
        self.inner.tasks.spawn(async move {
            let _active_run = active_run;
            runtime.end_export(work, end).await;
        });

        Ok((
            WorkSubmissionAccepted {
                operation_id,
                snapshot,
                titles,
            },
            update,
        ))
    }

    async fn end_export(
        self,
        work: tokio::task::JoinHandle<
            abb_media_pipeline::errors::Result<
                abb_media_pipeline::processing::ProcessCommandResult,
            >,
        >,
        end: ExportEnd,
    ) {
        let result = work
            .await
            .map(|inner| inner.map_err(AppError::from))
            .unwrap_or_else(|stopped| {
                log::error!("export {} stopped: {stopped}", end.operation_id);
                for cancel in &end.title_cancels {
                    cancel.cancel();
                }
                Err(AppError::General(
                    "The export stopped on an internal error.".to_string(),
                ))
            });
        for title in &end.titles {
            title.end();
        }
        let finished = self.finish_processing_and_emit(&end.host, &end.operation_id, result);
        if let (Some(on_finished), Some(snapshot)) = (end.on_finished, finished) {
            on_finished(snapshot);
        }
    }

    fn output_listener(
        &self,
        host: &Host,
        operation_id: &OperationId,
        index: usize,
    ) -> Box<dyn Fn(Option<abb_media_pipeline::processing::OutputUpdate>) + Send + Sync> {
        let runtime: Weak<WorkRuntimeInner> = Arc::downgrade(&self.inner);
        let host = host.clone();
        let operation_id = operation_id.clone();
        Box::new(move |update| {
            let Some(inner) = runtime.upgrade() else {
                return;
            };
            let runtime = WorkRuntime { inner };
            let update = {
                let mut ops = runtime.operations();
                ops.state
                    .set_output_update(&operation_id, index, update)
                    .map(|snapshot| ops.state.publish(snapshot))
            };
            if let Some(update) = update {
                runtime.emit_update(&host, update);
            }
        })
    }

    pub(crate) async fn stop_title(
        &self,
        host: &Host,
        operation_id: &OperationId,
        index: usize,
        title: &TitleOutput,
    ) -> bool {
        let child = self.operations().state.child_job_id(operation_id, index);
        if let Some(child) = child {
            if let Err(error) = self.cancel_operation(host, operation_id.clone(), Some(child)) {
                log::warn!("Failed to cancel a title for restart: {error}");
            }
        }
        title.settled().await
    }

    pub(crate) fn begin_metadata_save_operation(
        &self,
        host: &Host,
        input_files: &[String],
    ) -> Result<(OperationId, CancellationToken)> {
        let operation_id = OperationId::new();
        let sequence = self.inner.sequence.fetch_add(1, Ordering::SeqCst);
        let count = input_files.len();
        let title = format!("Metadata save ({count} file{})", plural_suffix(count));
        let snapshot =
            new_metadata_save_snapshot(operation_id.clone(), sequence, title, input_files);
        let cancel_tokens = CancelTokens::per_title(1);
        let cancel_token = cancel_tokens.titles().remove(0);
        let live = Live {
            titles: cancel_tokens,
            sources: Vec::new(),
        };
        let (snapshot, update) = {
            let mut ops = self.operations();
            let snapshot = ops.accept(snapshot, live);
            let update = ops.state.publish(snapshot.clone());
            (snapshot, update)
        };

        log_work_operation(WorkOperationLogEvent::Accepted, &snapshot);
        self.emit_update(host, update);
        self.mark_running_and_emit(host, &operation_id);

        Ok((operation_id, cancel_token))
    }

    pub(crate) fn record_metadata_save_progress(
        &self,
        host: &Host,
        operation_id: &OperationId,
        event: &ProgressEvent,
    ) {
        self.apply_progress_and_emit(host, operation_id, event);
    }

    pub(crate) fn finish_metadata_save_operation(
        &self,
        host: &Host,
        operation_id: &OperationId,
        run: InlineRunTerminal<'_>,
    ) -> Result<OperationSnapshot> {
        let (snapshot, update) = {
            let mut ops = self.operations();
            let snapshot = ops.finish(operation_id, |state| {
                state.complete_from_summary(operation_id, run.summary, run.children, now_ms())
            })?;
            let update = ops.state.publish(snapshot.clone());
            (snapshot, update)
        };
        log_work_operation(WorkOperationLogEvent::Terminal, &snapshot);
        self.emit_update(host, update);
        Ok(snapshot)
    }

    fn apply_progress_and_emit(
        &self,
        host: &Host,
        operation_id: &OperationId,
        event: &ProgressEvent,
    ) {
        let applied = {
            let mut ops = self.operations();
            ops.state
                .apply_progress_event(operation_id, event, now_ms())
                .map(|snapshot| ops.state.publish(snapshot))
        };
        match applied {
            Ok(update) => self.emit_update(host, update),
            Err(error) => log::warn!(
                "Failed to apply progress event for operation {}: {}",
                operation_id,
                error
            ),
        }
    }

    pub fn list_operations(&self) -> super::WorkOperationsSnapshot {
        self.operations().state.list()
    }

    pub(crate) fn unfinished_exports(&self) -> Vec<OperationId> {
        self.operations().state.unfinished_export_ids()
    }

    pub(crate) fn cancel_operation(
        &self,
        host: &Host,
        operation_id: OperationId,
        child_job_id: Option<String>,
    ) -> Result<OperationSnapshot> {
        let (snapshot, update) = match child_job_id {
            None => self.cancel_whole_operation(&operation_id)?,
            Some(child_job_id) => self.cancel_title(&operation_id, &child_job_id)?,
        };
        self.emit_update(host, update);
        Ok(snapshot)
    }

    fn cancel_whole_operation(
        &self,
        operation_id: &OperationId,
    ) -> Result<(OperationSnapshot, super::WorkOperationsUpdate)> {
        let (snapshot, update) = {
            let mut ops = self.operations();
            let snapshot = ops.cancel_all(operation_id)?;
            let update = ops.state.publish(snapshot.clone());
            (snapshot, update)
        };
        if let OperationState::Active {
            status: ActiveStatus::Cancelling,
            ..
        } = snapshot.state
        {
            log_work_operation(WorkOperationLogEvent::CancelRequested, &snapshot);
        }
        Ok((snapshot, update))
    }

    fn cancel_title(
        &self,
        operation_id: &OperationId,
        child_job_id: &str,
    ) -> Result<(OperationSnapshot, super::WorkOperationsUpdate)> {
        let (snapshot, cancelled, update) = {
            let mut ops = self.operations();
            let (snapshot, cancelled) = ops.cancel_title(operation_id, child_job_id)?;
            let update = ops.state.publish(snapshot.clone());
            (snapshot, cancelled, update)
        };
        if cancelled {
            log::info!(
                "title_cancel_requested operation_id={operation_id} child_job_id={child_job_id}"
            );
        }
        Ok((snapshot, update))
    }

    fn mark_running_and_emit(&self, host: &Host, operation_id: &OperationId) {
        let marked = {
            let mut ops = self.operations();
            ops.state
                .mark_running(operation_id, now_ms())
                .map(|snapshot| {
                    let update = ops.state.publish(snapshot.clone());
                    (snapshot, update)
                })
        };
        match marked {
            Ok((snapshot, update)) => {
                if let OperationState::Active {
                    status: ActiveStatus::Running,
                    ..
                } = snapshot.state
                {
                    log_work_operation(WorkOperationLogEvent::Running, &snapshot);
                }
                self.emit_update(host, update);
            }
            Err(error) => log::warn!("Failed to mark work operation running: {}", error),
        }
    }

    fn finish_processing_and_emit(
        &self,
        host: &Host,
        operation_id: &OperationId,
        result: Result<abb_media_pipeline::processing::ProcessCommandResult>,
    ) -> Option<OperationSnapshot> {
        let snapshot_result = {
            let mut ops = self.operations();
            ops.finish(operation_id, |state| match &result {
                Ok(result) => state.complete_from_process_result(operation_id, result, now_ms()),
                Err(error) => terminalize_aborted_run(state, operation_id, error),
            })
            .map(|snapshot| {
                let update = ops.state.publish(snapshot.clone());
                (snapshot, update)
            })
        };

        match snapshot_result {
            Ok((snapshot, update)) => {
                log_work_operation(WorkOperationLogEvent::Terminal, &snapshot);
                self.emit_update(host, update);
                Some(snapshot)
            }
            Err(error) => {
                log::warn!("Failed to terminalize work operation: {}", error);
                None
            }
        }
    }

    pub(crate) fn sources_in_use(&self) -> HashSet<PathBuf> {
        self.operations().sources_in_use()
    }

    pub(crate) fn sources_held(&self) -> HashSet<PathBuf> {
        self.operations().sources_held()
    }

    pub(crate) fn subscribe_changes(&self) -> tokio::sync::watch::Receiver<u64> {
        self.inner.changes.subscribe()
    }

    fn operations(&self) -> MutexGuard<'_, Operations> {
        self.inner
            .operations
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
    }

    fn emit_update(&self, host: &Host, update: super::WorkOperationsUpdate) {
        self.inner.changes.send_modify(|change| *change += 1);
        host.emit(EngineEvent::WorkOperations(update));
    }
}

struct ExportEnd {
    host: Host,
    operation_id: OperationId,
    titles: Vec<Arc<TitleOutput>>,
    title_cancels: Vec<CancellationToken>,
    on_finished: Option<OnFinished>,
}

fn collect_raw_source_paths(
    payload: &abb_media_pipeline::processing::ProcessPayload,
) -> Vec<Vec<PathBuf>> {
    payload
        .titles
        .iter()
        .map(|title| {
            title
                .sources
                .iter()
                .map(|source| PathBuf::from(&source.path))
                .collect()
        })
        .collect()
}

fn canonicalize_source_paths(raw: Vec<Vec<PathBuf>>) -> Vec<Vec<PathBuf>> {
    raw.into_iter()
        .map(|paths| {
            paths
                .into_iter()
                .map(|path| std::fs::canonicalize(&path).unwrap_or(path))
                .collect()
        })
        .collect()
}

#[derive(Clone, Copy)]
enum WorkOperationLogEvent {
    Accepted,
    Running,
    CancelRequested,
    Terminal,
}

fn log_work_operation(event: WorkOperationLogEvent, snapshot: &OperationSnapshot) {
    log::info!("{}", format_work_operation_record(event, snapshot));
}

fn format_work_operation_record(
    event: WorkOperationLogEvent,
    snapshot: &OperationSnapshot,
) -> String {
    let counts = snapshot.counts;
    format!(
        "work_operation event={} operation_id={} kind={} status={} total={} succeeded={} skipped={} cancelled={} failed={}",
        work_operation_event_label(event),
        snapshot.operation_id,
        snapshot.kind.log_label(),
        work_operation_status_label(snapshot.state),
        snapshot.children.len(),
        counts.completed,
        counts.skipped,
        counts.cancelled,
        counts.failed,
    )
}

fn work_operation_event_label(event: WorkOperationLogEvent) -> &'static str {
    match event {
        WorkOperationLogEvent::Accepted => "accepted",
        WorkOperationLogEvent::Running => "running",
        WorkOperationLogEvent::CancelRequested => "cancel_requested",
        WorkOperationLogEvent::Terminal => "terminal",
    }
}

fn work_operation_status_label(state: OperationState) -> &'static str {
    match state {
        OperationState::Accepted => "accepted",
        OperationState::Active { status, .. } => match status {
            ActiveStatus::Running => "running",
            ActiveStatus::Cancelling => "cancelling",
        },
        OperationState::Finished { status, .. } => match status {
            FinishedStatus::Completed => "completed",
            FinishedStatus::Cancelled => "cancelled",
            FinishedStatus::Failed => "failed",
            FinishedStatus::Mixed => "mixed",
        },
    }
}

fn plural_suffix(count: usize) -> &'static str {
    if count == 1 {
        ""
    } else {
        "s"
    }
}

pub struct InlineRunTerminal<'a> {
    pub summary: &'a OperationResultSummary,
    pub children: &'a [(usize, ProcessResultStatus, String)],
}

fn build_processing_snapshot(
    request: &SubmitProcessingOperationRequest,
    sequence: u64,
) -> OperationSnapshot {
    new_processing_snapshot(
        request.operation_id.clone(),
        sequence,
        request.title.trim().to_string(),
        &request.payload.titles,
    )
}

fn terminalize_aborted_run(
    state: &mut WorkRuntimeState,
    operation_id: &OperationId,
    error: &AppError,
) -> Result<OperationSnapshot> {
    match error {
        AppError::Cancellation(message) => state.cancel(operation_id, message.clone(), now_ms()),
        error @ (AppError::Media(_)
        | AppError::FileValidation(_)
        | AppError::InvalidInput(_)
        | AppError::StaleIntent(_)
        | AppError::Io(_)
        | AppError::SecureStorage(_)
        | AppError::General(_)
        | AppError::Closing
        | AppError::AlreadyRunning(_)) => state.fail(operation_id, error.to_string(), now_ms()),
    }
}

pub(crate) fn now_ms() -> i64 {
    use std::time::{SystemTime, UNIX_EPOCH};
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as i64)
        .unwrap_or(0)
}

#[cfg(test)]
#[path = "runtime_tests.rs"]
mod tests;
