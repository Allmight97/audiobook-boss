use std::fs;
use std::future::Future;
use std::path::{Path, PathBuf};
use std::pin::Pin;
use std::sync::{Arc, Mutex, OnceLock};

mod cancellation;
mod job_state;
mod progress;
mod providers;
mod scoped_output;
mod session_lifecycle;
mod staging;
mod types;
mod ui;

const AUTH_REGISTRATION_TIMEOUT: std::time::Duration = std::time::Duration::from_secs(60);
pub use ui::{
    ConnectionTest, IndexerCategoryOption, IndexerDraftSnapshot, IndexerWorkSnapshot,
    ReleaseGrabSnapshot, ReleaseGrabStatus, RemoteDraftStatus, RemoteLibrarySnapshot,
    RemoteUiIntent, RemoteUiSnapshot,
};
pub(crate) use ui::{RemoteUiResult, RemoteUiRun};
mod vault;

#[cfg(test)]
pub(crate) use job_state::{AcquisitionOutcome, TitlesOutcome};
use providers::audible::{AudibleProvider, PendingAudibleAuth};
use providers::indexer::{IndexerProvider, ReqwestProwlarrAdapter};
#[cfg(test)]
pub(crate) use session_lifecycle::AcquireTitles;
use session_lifecycle::RemoteAcquisitionLifecycle;
use staging::RemoteSourceStaging;
#[cfg(test)]
pub(crate) use types::AcquisitionWork;
pub(crate) use types::{AcquiredContent, AcquiredJob, PdfTitle, StagedPdf};

#[cfg(test)]
pub(crate) fn staging_session_root(cache_dir: &std::path::Path) -> PathBuf {
    RemoteSourceStaging::new(cache_dir)
        .expect("staging folder")
        .session_root()
}
use types::{
    ProviderId as RemoteProviderId, RemoteAuthStartResponse as RemoteAuthStart,
    RemoteSourceAccountState as RemoteAccountState,
};
use vault::{KeyringSecretVault, SecretVault};

use crate::{AppError, Result};

pub(crate) struct RemoteSourceConfig {
    pub(crate) cache_dir: PathBuf,
    pub(crate) settings: crate::app_settings::SettingsRuntime,
    pub(crate) app_identifier: String,
    pub(crate) power: abb_media_pipeline::power::PowerManager,
    pub(crate) host: crate::host::Host,
    pub(crate) tasks: crate::engine_tasks::EngineTasks,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct HandoffOutcome {
    pub(crate) handoff: AcquisitionHandoff,
    pub(crate) diagnostics: Vec<RemoteSourceDiagnostic>,
}

impl From<AcquisitionHandoff> for HandoffOutcome {
    fn from(handoff: AcquisitionHandoff) -> Self {
        Self {
            handoff,
            diagnostics: Vec::new(),
        }
    }
}

pub(crate) type Handoff = Arc<
    dyn Fn(types::AcquiredJob) -> Pin<Box<dyn Future<Output = HandoffOutcome> + Send>>
        + Send
        + Sync,
>;

#[derive(Clone)]
pub(crate) struct RemoteSourceRuntime {
    inner: Arc<RemoteSourceRuntimeInner>,
}

struct RemoteSourceRuntimeInner {
    ui: Arc<Mutex<ui::UiState>>,
    ui_host: crate::host::Host,
    power: abb_media_pipeline::power::PowerManager,
    settings: crate::app_settings::SettingsRuntime,
    vault: Box<dyn SecretVault>,
    lifecycle: RemoteAcquisitionLifecycle,
    indexer_adapter: ReqwestProwlarrAdapter,
    tasks: crate::engine_tasks::EngineTasks,
    handoff: OnceLock<Handoff>,
    indexer_turn: Arc<tokio::sync::RwLock<()>>,
    sent_releases: Mutex<std::collections::HashSet<String>>,
    sign_in_writes: Mutex<()>,
}

impl RemoteSourceRuntime {
    pub(crate) fn new(config: RemoteSourceConfig) -> Result<Self> {
        let ui = Arc::new(Mutex::new(ui::UiState::seeded(
            &config.settings.indexer_connection(),
        )));
        Ok(Self {
            inner: Arc::new(RemoteSourceRuntimeInner {
                ui: ui.clone(),
                ui_host: config.host.clone(),
                power: config.power,
                settings: config.settings,
                vault: Box::new(KeyringSecretVault::for_app_identifier(
                    &config.app_identifier,
                )),
                lifecycle: RemoteAcquisitionLifecycle::new(
                    RemoteSourceStaging::new(&config.cache_dir)?,
                    config.host,
                    ui,
                    session_lifecycle::audible_acquire(),
                ),
                indexer_adapter: ReqwestProwlarrAdapter::new(),
                tasks: config.tasks,
                handoff: OnceLock::new(),
                indexer_turn: Arc::default(),
                sent_releases: Mutex::default(),
                sign_in_writes: Mutex::default(),
            }),
        })
    }

    pub(crate) fn set_handoff(&self, handoff: Handoff) {
        #[expect(
            clippy::let_underscore_must_use,
            reason = "set once by the engine after the session exists"
        )]
        let _ = self.inner.handoff.set(handoff);
    }

    pub(crate) fn staging_root(&self) -> PathBuf {
        self.inner.lifecycle.staging.session_root()
    }

    pub(crate) fn abort_acquisitions(&self) {
        self.inner.lifecycle.abort_all_acquisition_tasks();
    }

    pub(crate) fn running_acquisitions(&self) -> Vec<String> {
        self.inner.lifecycle.running_acquisitions()
    }

    pub(crate) fn cleanup_abandoned_sessions(&self) -> Result<()> {
        self.inner.lifecycle.cleanup_abandoned_sessions()
    }

    pub(crate) fn account_state(
        &self,
        provider_id: RemoteProviderId,
    ) -> Result<RemoteAccountState> {
        match provider_id {
            RemoteProviderId::Audible => AudibleProvider::account_state(self.inner.vault.as_ref()),
            RemoteProviderId::Indexer => IndexerProvider::account_state(
                &self.inner.settings.indexer_connection(),
                self.inner.vault.as_ref(),
            ),
        }
    }

    pub(in crate::remote_source) fn start_auth(
        &self,
    ) -> Result<(RemoteAuthStart, PendingAudibleAuth)> {
        let (authorization_url, pending) = AudibleProvider::start_auth()?;
        Ok((RemoteAuthStart { authorization_url }, pending))
    }

    pub(in crate::remote_source) async fn complete_auth(
        &self,
        pending: PendingAudibleAuth,
        authorization_code: String,
    ) -> Result<RemoteAccountState> {
        let registration = async {
            tokio::time::timeout(
                AUTH_REGISTRATION_TIMEOUT,
                AudibleProvider::register_auth(pending, authorization_code),
            )
            .await
            .map_err(|_| {
                AppError::General(
                    "Amazon did not finish the sign-in in time. Connect again.".into(),
                )
            })?
        };
        let auth = self.inner.tasks.until_closing(registration).await?;
        let runtime = self.clone();
        let write = self.inner.tasks.admit(|| {
            #[expect(clippy::disallowed_methods, reason = "joined by complete_auth")]
            let write = tokio::task::spawn_blocking(move || {
                let _write = runtime.sign_in_write();
                AudibleProvider::persist_auth(runtime.inner.vault.as_ref(), &auth)
            });
            write
        })?;
        write
            .await
            .map_err(|_| AppError::General("Audible credential persistence failed.".into()))?
    }

    fn sign_in_write(&self) -> std::sync::MutexGuard<'_, ()> {
        self.inner
            .sign_in_writes
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
    }

    fn disconnect_credentials(&self) -> Result<RemoteAccountState> {
        {
            let _write = self.sign_in_write();
            AudibleProvider::logout(self.inner.vault.as_ref())?;
        }
        let account = self.account_state(RemoteProviderId::Audible);
        {
            let mut state = self.ui();
            state.disconnected();
            state.account_disconnected(account.as_ref().ok().cloned());
        }
        self.inner
            .lifecycle
            .cleanup_logout_sessions_without_handoff()?;
        self.inner.lifecycle.clear_jobs();
        account
    }

    pub(crate) async fn search_releases(
        &self,
        request: types::RemoteReleaseSearchRequest,
    ) -> Result<types::RemoteReleaseSearchResponse> {
        let _turn = self.indexer_turn()?;
        self.forget_sent_releases();
        let connection = self.configured_indexer_connection().await?;
        self.inner
            .tasks
            .until_closing(IndexerProvider::search_releases(
                &self.inner.indexer_adapter,
                connection,
                request,
            ))
            .await
    }

    pub(crate) async fn grab_release(
        &self,
        request: types::RemoteReleaseGrabRequest,
    ) -> Result<types::RemoteReleaseGrabResponse> {
        let _turn = self.indexer_turn()?;
        let key = request.release.key.clone();
        if !self.sent_releases().insert(key.clone()) {
            return Ok(types::RemoteReleaseGrabResponse {
                delivery: types::GrabDelivery::Sent,
                message: "Already sent to downloader.".to_string(),
                diagnostics: Vec::new(),
            });
        }
        let _active_work = self.inner.power.begin();
        let response = async {
            let connection = self.configured_indexer_connection().await?;
            self.inner
                .tasks
                .until_closing(IndexerProvider::grab_release(
                    &self.inner.indexer_adapter,
                    connection,
                    request,
                ))
                .await
        }
        .await;
        if !response
            .as_ref()
            .is_ok_and(|response| response.delivery == types::GrabDelivery::Sent)
        {
            self.sent_releases().remove(&key);
        }
        response
    }

    fn indexer_turn(&self) -> Result<tokio::sync::RwLockReadGuard<'_, ()>> {
        self.inner.indexer_turn.try_read().map_err(|_| {
            AppError::InvalidInput(
                "Wait for the Indexer connection save to finish before searching or grabbing."
                    .to_string(),
            )
        })
    }

    fn sent_releases(&self) -> std::sync::MutexGuard<'_, std::collections::HashSet<String>> {
        self.inner
            .sent_releases
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
    }

    fn forget_sent_releases(&self) {
        self.sent_releases().clear();
    }

    async fn configured_indexer_connection(
        &self,
    ) -> Result<providers::indexer::ConfiguredIndexerConnection> {
        let connection = self.inner.settings.indexer_connection();
        self.vault_blocking(move |runtime| {
            IndexerProvider::configured_connection(connection, runtime.inner.vault.as_ref())
        })
        .await
    }

    pub(crate) async fn indexer_api_key_configured(&self) -> Result<bool> {
        let connection = self.inner.settings.indexer_connection();
        self.vault_blocking(move |runtime| {
            IndexerProvider::api_key_configured(&connection, runtime.inner.vault.as_ref())
        })
        .await
    }

    pub(in crate::remote_source) async fn persist_audible_sign_in_rejection(
        &self,
        refused: providers::audible::Auth,
    ) -> Result<()> {
        if let Err(error) = self
            .vault_blocking(move |runtime| {
                let _write = runtime.sign_in_write();
                AudibleProvider::mark_sign_in_rejected(runtime.inner.vault.as_ref(), &refused)
            })
            .await
        {
            log::error!("Failed to persist Audible sign-in rejection: {error}");
            return Err(error);
        }
        Ok(())
    }

    async fn vault_blocking<T: Send + 'static>(
        &self,
        work: impl FnOnce(&RemoteSourceRuntime) -> Result<T> + Send + 'static,
    ) -> Result<T> {
        let runtime = self.clone();
        let read = self.inner.tasks.admit(|| {
            #[expect(clippy::disallowed_methods, reason = "joined by vault_blocking")]
            let read = tokio::task::spawn_blocking(move || work(&runtime));
            read
        })?;
        read.await
            .map_err(|error| AppError::General(error.to_string()))?
    }

    pub(crate) async fn test_indexer_connection(
        &self,
        update: types::RemoteIndexerConnectionUpdate,
    ) -> Result<types::RemoteIndexerConnectionTestResult> {
        let (base_url, api_key) = self
            .vault_blocking(move |runtime| {
                IndexerProvider::draft_credentials(runtime.inner.vault.as_ref(), update)
            })
            .await?;
        self.inner
            .tasks
            .until_closing(IndexerProvider::test_connection(
                &self.inner.indexer_adapter,
                base_url,
                api_key,
            ))
            .await
    }

    pub(crate) async fn start_acquisition(&self, work: types::AcquisitionWork) -> Result<()> {
        self.inner
            .lifecycle
            .start_acquisition(self.clone(), work)
            .await
    }
}

fn read_authorization_code(path: Option<String>) -> Result<String> {
    let path = path
        .as_deref()
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .ok_or_else(|| {
            AppError::InvalidInput("Paste the address Amazon opened after sign-in.".to_string())
        })?;
    let response_url = read_handoff_url(PathBuf::from(path))?;
    AudibleProvider::authorization_code(&response_url)
}

fn read_handoff_url(path: PathBuf) -> Result<String> {
    if let Some(response_url) = direct_response_url_from_input(&path) {
        return Ok(response_url);
    }
    let metadata = fs::symlink_metadata(&path)?;
    if metadata.file_type().is_symlink() {
        return Err(AppError::InvalidInput(
            "Audible auth handoff path must not be a symlink.".to_string(),
        ));
    }
    let content = fs::read_to_string(path)?;
    let response_url = content.trim().to_string();
    if response_url.is_empty() {
        return Err(AppError::InvalidInput(
            "Audible auth handoff file was empty.".to_string(),
        ));
    }
    Ok(response_url)
}

fn direct_response_url_from_input(path: &Path) -> Option<String> {
    let input = path.as_os_str().to_str()?.trim();
    if input.starts_with("https://") || input.starts_with("http://") {
        return Some(input.to_string());
    }
    None
}

pub use progress::{AcquisitionProgress, AcquisitionStage, ItemPosition};
pub use types::*;

#[cfg(test)]
#[path = "remote_source_tests.rs"]
pub(crate) mod tests;

#[cfg(test)]
#[path = "test_support_tests.rs"]
pub(crate) mod test_support;
