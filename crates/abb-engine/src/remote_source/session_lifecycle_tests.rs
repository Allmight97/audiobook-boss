use crate::remote_source::tests::{recorded_job_ids, test_runtime, test_runtime_acquiring};
use crate::remote_source::types::{
    AcquisitionPlan, AcquisitionSelection, AcquisitionWork, RemoteAcquisitionFailureKind,
};
use crate::remote_source::AcquireTitles;
use std::sync::{Arc, Mutex};
use std::time::Duration;
use tempfile::TempDir;

async fn settled_diagnostics(
    runtime: &crate::remote_source::RemoteSourceRuntime,
) -> Vec<RemoteAcquisitionFailureKind> {
    for _ in 0..500 {
        {
            let jobs = runtime.inner.lifecycle.jobs.lock().expect("jobs");
            if let Some(job) = jobs.values().next().filter(|job| job.state.is_done()) {
                return job
                    .state
                    .snapshot()
                    .diagnostics
                    .iter()
                    .map(|diagnostic| diagnostic.kind.clone())
                    .collect();
            }
        }
        tokio::time::sleep(Duration::from_millis(10)).await;
    }
    panic!("the acquisition never settled");
}

#[tokio::test]
async fn an_acquisition_with_no_stored_sign_in_fails_as_auth_required() {
    let root = TempDir::new().expect("temp root");
    let runtime = test_runtime(&root);

    runtime
        .start_acquisition(AcquisitionWork::Titles(AcquisitionPlan {
            selections: vec![AcquisitionSelection {
                title_id: "B000000001".to_string(),
                include_supplemental_pdf: false,
            }],
        }))
        .await
        .expect("the job starts");

    assert_eq!(
        settled_diagnostics(&runtime).await,
        [RemoteAcquisitionFailureKind::AuthRequired]
    );
}

#[expect(
    clippy::disallowed_methods,
    reason = "moves a test's own staging folder, never a user file"
)]
fn move_dir(from: &std::path::Path, to: &std::path::Path) {
    std::fs::rename(from, to).expect("move the folder");
}

fn acquire_until_cancelled(arrived: tokio::sync::oneshot::Sender<()>) -> AcquireTitles {
    let arrived = Arc::new(Mutex::new(Some(arrived)));
    Arc::new(move |request| {
        let arrived = arrived.clone();
        Box::pin(async move {
            std::fs::write(request.job_dir.join("book.m4b.partial"), b"partial").expect("partial");
            if let Some(arrived) = arrived.lock().expect("arrived").take() {
                arrived.send(()).expect("test waits for the job");
            }
            std::future::pending().await
        })
    })
}

#[tokio::test(start_paused = true)]
async fn a_cancel_removes_the_staging_folder_even_when_the_first_purges_are_refused() {
    let root = TempDir::new().expect("temp root");
    let (settings, _, _) = crate::app_settings::SettingsRuntime::start(
        root.path().join("config"),
        abb_media_pipeline::power::PowerManager::default(),
    );
    let (arrived, at_work) = tokio::sync::oneshot::channel();
    let runtime = test_runtime_acquiring(&root, settings, acquire_until_cancelled(arrived));
    runtime
        .start_acquisition(AcquisitionWork::Titles(AcquisitionPlan {
            selections: vec![AcquisitionSelection {
                title_id: "B000000001".to_string(),
                include_supplemental_pdf: false,
            }],
        }))
        .await
        .expect("the job starts");
    at_work.await.expect("the job is running");
    let job_id = recorded_job_ids(&runtime).remove(0);
    let job_dir = runtime.inner.lifecycle.staging.session_root().join(&job_id);
    let held = job_dir.with_extension("held");
    move_dir(&job_dir, &held);
    std::os::unix::fs::symlink(&held, &job_dir).expect("the purge refuses a symlink");

    runtime.cancel_acquisition(&job_id).expect("cancel");
    tokio::task::yield_now().await;
    assert!(
        job_dir.symlink_metadata().is_ok(),
        "the first purge attempt is refused"
    );

    runtime.inner.tasks.spawn(async move {
        tokio::time::sleep(Duration::from_millis(250)).await;
        std::fs::remove_file(&job_dir).expect("remove the symlink");
        move_dir(&held, &job_dir);
    });
    runtime.inner.tasks.close();
    runtime.inner.tasks.wait().await;

    let job_dir = runtime.inner.lifecycle.staging.session_root().join(&job_id);
    assert!(
        !job_dir.exists(),
        "a retry removes the folder once the refusal clears"
    );
}

#[tokio::test]
async fn an_acquisition_auth_rejection_persists_needs_auth_in_the_vault() {
    let root = TempDir::new().expect("temp root");
    let vault = crate::remote_source::test_support::MemoryVault::default();
    let auth = crate::remote_source::providers::audible::tests::fixture_auth();
    crate::remote_source::providers::audible::AudibleProvider::persist_auth(&vault, &auth)
        .expect("persist auth");
    let runtime =
        crate::remote_source::tests::test_runtime_with(&root, Some(Box::new(vault)), None);
    let mut outcome = super::AcquisitionOutcome::failed(
        RemoteAcquisitionFailureKind::AuthRequired,
        "Audible rejected the sign-in (HTTP 401).".to_string(),
    );

    super::persist_acquisition_auth_rejection(&runtime, auth, &mut outcome).await;

    let state = crate::remote_source::providers::audible::AudibleProvider::account_state(
        runtime.inner.vault.as_ref(),
    )
    .expect("read state after acquisition auth rejection");
    assert_eq!(
        state.status,
        crate::remote_source::types::RemoteAccountStatus::NeedsAuth
    );
}

#[tokio::test]
async fn a_failed_vault_write_on_acquisition_auth_rejection_adds_a_diagnostic() {
    let root = TempDir::new().expect("temp root");
    let vault = crate::remote_source::test_support::MemoryVault::default()
        .failing_writes(|| crate::AppError::SecureStorage("keychain locked".to_string()));
    let auth = crate::remote_source::providers::audible::tests::fixture_auth();
    vault.seed(
        "audible.us.auth",
        &serde_json::to_string(&auth).expect("serialize auth"),
    );
    let runtime =
        crate::remote_source::tests::test_runtime_with(&root, Some(Box::new(vault)), None);
    let mut outcome = super::AcquisitionOutcome::failed(
        RemoteAcquisitionFailureKind::AuthRequired,
        "Audible rejected the sign-in (HTTP 401).".to_string(),
    );

    super::persist_acquisition_auth_rejection(&runtime, auth, &mut outcome).await;

    let super::AcquisitionOutcome::Failed { diagnostics } = outcome else {
        panic!("expected failed outcome");
    };
    assert!(
        diagnostics.iter().any(|diagnostic| diagnostic
            .message
            .contains("Could not save Audible sign-in status")),
        "{diagnostics:?}"
    );
}

#[tokio::test]
async fn a_locked_keychain_during_acquisition_does_not_reject_a_connected_account() {
    let root = TempDir::new().expect("temp root");
    let vault = crate::remote_source::test_support::MemoryVault::default()
        .failing_reads(|| crate::AppError::SecureStorage("keychain locked".to_string()));
    let auth = crate::remote_source::providers::audible::tests::fixture_auth();
    vault.seed(
        "audible.us.auth",
        &serde_json::to_string(&auth).expect("serialize auth"),
    );
    let runtime =
        crate::remote_source::tests::test_runtime_with(&root, Some(Box::new(vault)), None);
    runtime.ui().account_disconnected(Some(
        crate::remote_source::types::RemoteSourceAccountState {
            provider_id: crate::remote_source::types::ProviderId::Audible,
            status: crate::remote_source::types::RemoteAccountStatus::Connected,
            message: None,
        },
    ));

    runtime
        .start_acquisition(AcquisitionWork::Titles(AcquisitionPlan {
            selections: vec![AcquisitionSelection {
                title_id: "B000000001".to_string(),
                include_supplemental_pdf: false,
            }],
        }))
        .await
        .expect("the job starts");

    assert_eq!(
        settled_diagnostics(&runtime).await,
        [RemoteAcquisitionFailureKind::ProviderPrivateProtocolFailed]
    );
    assert_eq!(
        runtime.ui_snapshot().account.expect("account").status,
        crate::remote_source::types::RemoteAccountStatus::Connected
    );
}

#[test]
fn a_cancel_during_staging_dir_creation_leaves_no_orphaned_folder() {
    let rt = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .max_blocking_threads(1)
        .build()
        .expect("single-blocking-thread runtime");

    rt.block_on(async {
        let root = TempDir::new().expect("temp root");
        let runtime = test_runtime(&root);
        let (entered_tx, entered_rx) = tokio::sync::oneshot::channel();
        let (release_tx, release_rx) = std::sync::mpsc::channel();
        let blocker = runtime.inner.tasks.spawn_blocking(move || {
            entered_tx.send(()).expect("signal blocking thread entered");
            release_rx.recv().expect("wait for release signal");
        });
        entered_rx.await.expect("blocking thread occupied");

        runtime
            .start_acquisition(AcquisitionWork::Titles(AcquisitionPlan {
                selections: vec![AcquisitionSelection {
                    title_id: "B000000001".to_string(),
                    include_supplemental_pdf: false,
                }],
            }))
            .await
            .expect("the job starts");
        let job_id = recorded_job_ids(&runtime).remove(0);
        tokio::task::yield_now().await;

        runtime.cancel_acquisition(&job_id).expect("cancel");
        tokio::task::yield_now().await;

        release_tx.send(()).expect("release blocking thread");
        blocker.await.expect("blocker finishes");
        runtime.inner.tasks.close();
        runtime.inner.tasks.wait().await;

        let job_dir = runtime.inner.lifecycle.staging.session_root().join(&job_id);
        assert!(
            !job_dir.exists(),
            "cancelling while staging dir creation is queued must not leave an orphaned folder"
        );
    });
}

#[tokio::test]
async fn a_staging_dir_failure_reports_materialization_failed() {
    let root = TempDir::new().expect("temp root");
    let runtime = test_runtime(&root);
    let outside = root.path().join("outside");
    std::fs::create_dir_all(&outside).expect("outside dir");
    let sessions = runtime.inner.lifecycle.staging.session_root();
    std::os::unix::fs::symlink(&outside, &sessions).expect("symlink sessions root");

    runtime
        .start_acquisition(AcquisitionWork::Titles(AcquisitionPlan {
            selections: vec![AcquisitionSelection {
                title_id: "B000000001".to_string(),
                include_supplemental_pdf: false,
            }],
        }))
        .await
        .expect("the job starts");

    assert_eq!(
        settled_diagnostics(&runtime).await,
        [RemoteAcquisitionFailureKind::MaterializationFailed]
    );
}
