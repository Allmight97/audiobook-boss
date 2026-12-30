use super::*;
use crate::remote_source::providers::audible::tests::signed_in_vault;
use crate::remote_source::AcquisitionSelection;

#[derive(Default)]
struct Updates(std::sync::Mutex<Vec<crate::session::SessionUpdate>>);

impl crate::EventSink for Updates {
    fn emit(&self, event: crate::EngineEvent) {
        if let crate::EngineEvent::Session(update) = event {
            self.0.lock().expect("updates").push(update);
        }
    }
}

fn library_read_ended() -> AppError {
    AppError::SecureStorage("library read ended".into())
}

#[tokio::test]
async fn the_library_load_after_an_account_read_is_published_as_busy_while_it_runs() {
    let root = tempfile::TempDir::new().expect("temp dir");
    let updates = std::sync::Arc::new(Updates::default());
    let (library_read, entered, release) = vault_gate();
    let runtime = crate::remote_source::tests::test_runtime_with(
        &root,
        Some(Box::new(signed_in_vault().gating_reads(
            1,
            library_read,
            library_read_ended,
        ))),
        Some(updates.clone()),
    );

    let load = runtime.inner.tasks.spawn(
        runtime
            .ui_begin(RemoteUiIntent::SelectLane {
                lane: ProviderId::Audible,
            })
            .finish(),
    );
    entered.await.expect("library load reads the vault");

    let last = updates
        .0
        .lock()
        .expect("updates")
        .iter()
        .rev()
        .find_map(|update| update.remote.clone())
        .expect("a remote part");
    assert!(last.busy);
    assert_eq!(
        runtime.ui().audible.library_status,
        RemoteDraftStatus::Running
    );

    release.send(()).expect("release library read");
    assert!(load.await.expect("tracked load").is_err());
}

#[test]
fn acquisition_choices_enforce_availability_and_preserve_explicit_pdf_choice_on_refresh() {
    let mut ui = UiState::default();
    ui.library_loaded(vec![
        title("available", true, true),
        title("blocked", false, false),
    ]);
    assert!(ui
        .begin(RemoteUiIntent::ToggleTitle {
            title_id: "blocked".into()
        })
        .is_err());
    ui.begin(RemoteUiIntent::ToggleTitle {
        title_id: "available".into(),
    })
    .expect("select available");
    ui.begin(RemoteUiIntent::TogglePdf {
        title_id: "available".into(),
    })
    .expect("exclude PDF");
    ui.library_loaded(vec![title("available", true, true)]);
    let UiAction::Acquire(AcquisitionWork::Titles(plan)) = ui
        .begin(RemoteUiIntent::AcquireSelected)
        .expect("acquire selection")
    else {
        panic!("acquire action")
    };
    assert_eq!(
        plan.selections,
        vec![AcquisitionSelection {
            title_id: "available".into(),
            include_supplemental_pdf: false
        }]
    );
    assert!(ui.begin(RemoteUiIntent::AcquireSelected).is_err());
    ui.set_acquisition(|acquisition| acquisition.acquiring = false);
    ui.begin(RemoteUiIntent::SelectLane {
        lane: ProviderId::Indexer,
    })
    .expect("change lane");
    assert!(ui.snapshot.selected_title_ids.is_empty());
    assert!(ui.begin(RemoteUiIntent::AcquireSelected).is_err());
}

#[test]
fn attaching_during_an_accepted_acquisition_retains_library_without_resending_it_on_progress() {
    let root = tempfile::TempDir::new().expect("temp dir");
    let updates = std::sync::Arc::new(Updates::default());
    let runtime =
        crate::remote_source::tests::test_runtime_with(&root, None, Some(updates.clone()));
    let request = runtime.ui().begin_library();
    assert!(runtime
        .ui()
        .library_result(request, &Ok(library(vec![title("retained", true, true)]))));
    runtime
        .ui()
        .begin(RemoteUiIntent::ToggleTitle {
            title_id: "retained".into(),
        })
        .expect("select title");
    runtime
        .ui()
        .begin(RemoteUiIntent::AcquireSelected)
        .expect("accept acquisition");
    let mut attached = crate::session::SessionUpdate::default();
    runtime.add_ui_parts(&mut attached, None);
    let (remote, library, acquisition) = (
        attached.remote,
        attached.remote_library,
        attached.remote_acquisition,
    );
    assert!(remote.is_some());
    assert!(acquisition.expect("attached acquisition").acquiring);
    assert_eq!(
        library.expect("attached library").titles[0].title_id,
        "retained"
    );
    runtime.publish_ui();
    assert_eq!(
        updates.0.lock().expect("events")[0]
            .remote_library
            .as_ref()
            .expect("changed library event")
            .titles[0]
            .title_id,
        "retained"
    );
    let since = runtime.ui_revisions();
    (runtime.inner.lifecycle.jobs.lock().expect("jobs")).insert(
        "progress-job".into(),
        crate::remote_source::job_state::tests::titles_job("progress-job").into(),
    );
    runtime.inner.lifecycle.apply_outcome(
        "progress-job",
        crate::remote_source::AcquisitionOutcome::failed(
            crate::remote_source::RemoteAcquisitionFailureKind::ProviderPrivateProtocolFailed,
            "fixture failure".into(),
        ),
    );
    let mut changed = crate::session::SessionUpdate::default();
    runtime.add_ui_parts(&mut changed, Some(since));
    let (remote, library, acquisition) = (
        changed.remote,
        changed.remote_library,
        changed.remote_acquisition,
    );
    assert!(remote.is_none());
    assert!(library.is_none());
    assert!(acquisition.expect("changed acquisition").job.is_some());
}

fn acquisition_failed_with(
    kind: crate::remote_source::RemoteAcquisitionFailureKind,
) -> crate::remote_source::AcquisitionSnapshot {
    crate::remote_source::job_state::tests::failed(
        "job-1",
        vec![crate::remote_source::RemoteSourceDiagnostic {
            kind,
            title_id: Some("B000000001".into()),
            message: "Audible license request failed.".into(),
        }],
    )
    .snapshot()
}

#[test]
fn only_a_refused_sign_in_during_acquisition_needs_auth() {
    use crate::remote_source::{RemoteAccountStatus, RemoteAcquisitionFailureKind};
    for (kind, expected) in [
        (
            RemoteAcquisitionFailureKind::AuthRequired,
            RemoteAccountStatus::NeedsAuth,
        ),
        (
            RemoteAcquisitionFailureKind::ProviderPrivateProtocolFailed,
            RemoteAccountStatus::Connected,
        ),
    ] {
        let mut ui = UiState::default();
        reread_account(&mut ui);

        ui.acquisition_changed(acquisition_failed_with(kind));

        assert_eq!(ui.snapshot().account.expect("account").status, expected);
        assert_eq!(reread_account(&mut ui).status, expected);
    }
}

#[test]
fn a_download_tick_sends_only_the_acquisition_part() {
    use crate::remote_source::progress::{acquisition_progress, AcquisitionStage};
    let root = tempfile::TempDir::new().expect("temp dir");
    let updates = std::sync::Arc::new(Updates::default());
    let runtime =
        crate::remote_source::tests::test_runtime_with(&root, None, Some(updates.clone()));
    runtime
        .ui()
        .library_loaded(vec![title("B000000001", true, true)]);
    (runtime.inner.lifecycle.jobs.lock().expect("jobs")).insert(
        "job-1".into(),
        crate::remote_source::job_state::tests::titles_job("job-1").into(),
    );
    runtime
        .ui()
        .set_acquisition(|acquisition| acquisition.acquiring = true);
    updates.0.lock().expect("updates").clear();

    for stage in [AcquisitionStage::License, AcquisitionStage::Download] {
        runtime.inner.lifecycle.update_job_progress(
            "job-1",
            acquisition_progress(stage, Some(0.5), Some(500), Some(1000)),
        );
    }

    let sent = updates.0.lock().expect("updates");
    assert_eq!(sent.len(), 2);
    for update in sent.iter() {
        assert!(update.remote.is_none());
        assert!(update.remote_library.is_none());
        assert!(update.remote_acquisition.is_some());
    }
}

#[test]
fn disconnecting_audible_clears_the_job_with_a_newer_acquisition_revision() {
    let mut ui = UiState::default();
    ui.acquisition_changed(acquisition_failed_with(
        crate::remote_source::RemoteAcquisitionFailureKind::ProviderPrivateProtocolFailed,
    ));
    let before = ui.acquisition.revision;
    ui.disconnected();
    assert!(ui.acquisition.job.is_none());
    assert!(ui.acquisition.revision > before);
}

#[test]
fn a_settling_job_frees_the_audible_lane_in_the_same_update() {
    let mut ui = UiState::default();
    ui.set_acquisition(|acquisition| acquisition.acquiring = true);
    assert!(ui.snapshot().busy);
    let running = crate::remote_source::job_state::tests::running(
        "job-1",
        crate::remote_source::progress::AcquisitionStage::Download,
    )
    .snapshot();
    let tick = ui.acquisition_changed(running);
    ui.set_acquisition(|acquisition| acquisition.acquiring = false);
    assert!(tick.remote.is_none());
    assert!(ui.snapshot().busy);
    let settled = ui.acquisition_changed(acquisition_failed_with(
        crate::remote_source::RemoteAcquisitionFailureKind::ProviderPrivateProtocolFailed,
    ));
    assert!(!settled.remote.expect("busy flipped").busy);
}

#[test]
fn indexer_work_makes_only_the_indexer_lane_busy() {
    let mut ui = UiState::default();
    ui.snapshot.indexer.searching = true;
    assert!(!ui.snapshot().busy);
    ui.snapshot.lane = ProviderId::Indexer;
    assert!(ui.snapshot().busy);
}

#[tokio::test]
async fn disconnect_is_refused_while_an_acquisition_is_accepted_or_unsettled_with_one_message() {
    let root = tempfile::TempDir::new().expect("temp dir");
    let runtime = crate::remote_source::tests::test_runtime(&root);
    let refusal = "Wait for the Audible acquisition and handoff before disconnecting.";

    runtime
        .ui()
        .set_acquisition(|acquisition| acquisition.acquiring = true);
    let accepted = runtime.ui_begin(RemoteUiIntent::Disconnect).finish().await;
    assert_eq!(
        accepted.err().expect("accepted").to_string(),
        format!("Invalid input: {refusal}")
    );

    runtime
        .ui()
        .set_acquisition(|acquisition| acquisition.acquiring = false);
    let running = crate::remote_source::job_state::tests::running(
        "job-1",
        crate::remote_source::progress::AcquisitionStage::Download,
    );
    runtime.ui().acquisition_changed(running.snapshot());
    let unsettled = runtime.ui_begin(RemoteUiIntent::Disconnect).finish().await;
    assert_eq!(
        unsettled.err().expect("unsettled").to_string(),
        format!("Invalid input: {refusal}")
    );

    runtime.ui().acquisition_changed(
        crate::remote_source::job_state::tests::validated("job-1", Vec::new()).snapshot(),
    );
    let handing_over = runtime.ui_begin(RemoteUiIntent::Disconnect).finish().await;
    assert_eq!(
        handing_over.err().expect("handing over").to_string(),
        format!("Invalid input: {refusal}")
    );

    runtime.ui().acquisition_changed(
        crate::remote_source::job_state::tests::imported("job-1", 1, Vec::new()).snapshot(),
    );
    runtime
        .ui_begin(RemoteUiIntent::Disconnect)
        .finish()
        .await
        .expect("a settled job lets Disconnect through");
}
