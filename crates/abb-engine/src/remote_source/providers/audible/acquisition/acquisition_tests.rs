use super::*;
use crate::remote_source::types::AcquisitionSelection;
use abb_audible_core::DecryptKind;
use abb_test_fixtures::fs_listing::files_under;

async fn job_after_license_reply(status: u16) -> TitlesOutcome {
    job_after_license_body(status, r#"{"message":"Refused"}"#).await
}

async fn job_after_license_body(status: u16, body: &str) -> TitlesOutcome {
    job_and_staging_after_license_body(status, body).await.0
}

async fn job_and_staging_after_license_body(
    status: u16,
    body: &str,
) -> (TitlesOutcome, tempfile::TempDir) {
    use crate::remote_source::providers::audible::http::stub::{signing_auth, stub_api};
    let (api, server) = stub_api(vec![
        (200, r#"{"item":{"title":"Book"}}"#.to_string()),
        (status, body.to_string()),
    ])
    .await;
    let root = tempfile::TempDir::new().expect("temp root");
    let mut job = TitlesOutcome::default();

    let download = download_title(
        &api,
        &signing_auth(),
        TitleAcquisitionRequest {
            title_id: "B000000001",
            include_pdf: false,
            job_id: "job-1",
            job_dir: root.path(),
            license_decrypt_context: None,
            progress_context: TitleProgressContext {
                title_id: "B000000001",
                item_index: 1,
                total_items: 1,
            },
        },
        &mut |_| {},
        &|| false,
    )
    .await;
    let outcome = match download {
        Ok(download) => unlock(download).await,
        Err(error) => Err(error),
    };
    record_title_outcome(&mut job, "job-1", "B000000001", outcome).expect("not cancelled");
    let requests = server.finished().await;
    assert!(
        requests[1]
            .request_line()
            .starts_with("POST /1.0/content/B000000001/licenserequest "),
        "{requests:?}"
    );
    assert_eq!(job.diagnostics.len(), 1);
    (job, root)
}

#[tokio::test]
async fn a_license_401_says_sign_in_is_needed() {
    let job = job_after_license_reply(401).await;

    assert_eq!(
        job.diagnostics[0].kind,
        RemoteAcquisitionFailureKind::AuthRequired
    );
}

#[tokio::test]
async fn a_license_403_fails_only_that_title() {
    let job = job_after_license_reply(403).await;

    assert_eq!(
        job.diagnostics[0].kind,
        RemoteAcquisitionFailureKind::ProviderPrivateProtocolFailed
    );
    assert!(
        job.diagnostics[0].message.contains("HTTP 403"),
        "{:?}",
        job.diagnostics[0]
    );
}

#[tokio::test]
async fn a_throttled_license_says_audible_is_limiting_downloads() {
    let job = job_after_license_body(
        200,
        r#"{"content_license":{"status_code":"Denied","drm_type":"Adrm","license_denial_reasons":[{"rejectionReason":"RequesterEligibility","validationType":"Membership"},{"rejectionReason":"CustomerThrottled","validationType":"Ownership"}]}}"#,
    )
    .await;

    assert_eq!(
        job.diagnostics[0].kind,
        RemoteAcquisitionFailureKind::LicenseDenied
    );
    assert!(
        job.diagnostics[0]
            .message
            .contains("temporarily limiting downloads"),
        "{:?}",
        job.diagnostics[0]
    );
}

#[tokio::test]
async fn a_denied_license_names_its_reasons() {
    let job = job_after_license_body(
        200,
        r#"{"content_license":{"status_code":"Denied","license_denial_reasons":[{"rejectionReason":"RequesterEligibility","validationType":"Membership"}]}}"#,
    )
    .await;

    assert_eq!(
        job.diagnostics[0].kind,
        RemoteAcquisitionFailureKind::LicenseDenied
    );
    assert!(
        job.diagnostics[0]
            .message
            .contains("RequesterEligibility (Membership)"),
        "{:?}",
        job.diagnostics[0]
    );
}

#[tokio::test]
async fn a_denied_license_that_carries_a_download_url_is_refused_not_downloaded() {
    let (job, staging) = job_and_staging_after_license_body(
        200,
        r#"{"content_license":{"status_code":"Denied","drm_type":"Adrm","content_metadata":{"content_url":{"offline_url":"http://cdn.invalid/book.m4b"}},"license_denial_reasons":[{"rejectionReason":"RequesterEligibility","validationType":"Membership"}]}}"#,
    )
    .await;

    assert_eq!(
        job.diagnostics[0].kind,
        RemoteAcquisitionFailureKind::LicenseDenied
    );
    assert!(
        job.diagnostics[0]
            .message
            .contains("RequesterEligibility (Membership)"),
        "{:?}",
        job.diagnostics[0]
    );
    assert!(files_under(staging.path()).is_empty());
}

#[test]
fn a_title_without_usable_audio_reports_exactly_its_own_diagnostic() {
    let mut job = TitlesOutcome::default();
    let specific = RemoteSourceDiagnostic {
        kind: RemoteAcquisitionFailureKind::ProtectedUnsupported,
        title_id: Some("B000000001".into()),
        message: "Audible returned Dash; not supported.".into(),
    };

    record_title_outcome(
        &mut job,
        "job-1",
        "B000000001",
        Ok(AcquiredTitle::Refused(specific.clone())),
    )
    .expect("record outcome");

    assert_eq!(job.diagnostics, vec![specific]);
    assert!(job.files.is_empty());
}

#[test]
fn item_staged_paths_do_not_use_provider_title_id() {
    let root = tempfile::TempDir::new().expect("temp root");
    let item_dir = staging::create_item_dir(root.path(), "item-1").expect("item dir");
    let unsafe_title_id = "../../account-title";

    let protected_path = staged_protected_source_path(&item_dir, DecryptKind::Aaxc);
    let materialized_path =
        staged_materialized_path(&item_dir, Some("../../account:title,?"), unsafe_title_id);

    assert_eq!(protected_path, item_dir.join("source.aaxc"));
    assert_eq!(materialized_path, item_dir.join("account - title.m4b"));
}

async fn unlock(download: TitleDownload) -> AudibleAcquisitionResult<AcquiredTitle> {
    let request = UnlockRequest {
        job_id: "job-1",
        progress_context: TitleProgressContext {
            title_id: "B000000001",
            item_index: 1,
            total_items: 1,
        },
        tasks: &crate::engine_tasks::EngineTasks::default(),
    };
    unlock_title(request, download, &mut |_| {}, &|| false).await
}

fn staged_title(folder: &Path, companion: Companion) -> (PathBuf, TitleDownload) {
    let audio = folder.join("Book.m4b");
    abb_test_fixtures::media::write_complete_frame_aac(&audio, 440);
    let staged = StagedTitle {
        item_dir: folder.to_path_buf(),
        title_name: Some("Book".to_string()),
        audio: ProvisionalCommittedFile::new(audio.clone()),
        plan: LicensePlan::ImportReady {
            url: "https://cdn.example.test/book.m4b".to_string(),
        },
        companion,
    };
    (audio, TitleDownload::Staged(Box::new(staged)))
}

#[tokio::test]
async fn a_title_that_is_never_unlocked_leaves_no_audio_behind() {
    let root = tempfile::TempDir::new().expect("temp root");
    let (audio, download) = staged_title(root.path(), Companion::default());
    assert!(audio.exists());
    drop(download);
    assert!(!audio.exists());
}

#[tokio::test]
async fn a_title_without_a_requested_pdf_keeps_its_validated_audio() {
    let root = tempfile::TempDir::new().expect("temp root");
    let (audio, download) = staged_title(root.path(), Companion::default());

    let acquired = match unlock(download).await {
        Ok(acquired) => acquired,
        Err(error) => panic!("{:?}", error.into_app_error()),
    };

    assert!(matches!(
        acquired,
        AcquiredTitle::Ready { assets, diagnostics, .. }
            if assets.is_empty() && diagnostics.is_empty()
    ));
    assert!(audio.exists());
}

#[test]
fn an_unlocking_title_is_shown_only_once_nothing_downloads() {
    use crate::remote_source::progress::acquisition_progress;
    let shown = std::sync::Mutex::new(Vec::new());
    let screen = Screen::new(|progress: AcquisitionProgress| {
        shown.lock().expect("shown").push(progress.stage);
    });
    let at = |stage| acquisition_progress(stage, None, None, None);
    screen.show_download(at(AcquisitionStage::Download));
    screen.show_when_nothing_downloads(at(AcquisitionStage::Validation));
    screen.nothing_downloads();
    screen.show_when_nothing_downloads(at(AcquisitionStage::Decryption));
    assert_eq!(
        *shown.lock().expect("shown"),
        [AcquisitionStage::Download, AcquisitionStage::Decryption]
    );
}

fn two_titles() -> AcquisitionPlan {
    let selections = ["B000000001", "B000000002"].map(|title_id| AcquisitionSelection {
        title_id: title_id.to_string(),
        include_supplemental_pdf: false,
    });
    AcquisitionPlan {
        selections: selections.to_vec(),
    }
}

#[tokio::test]
async fn every_title_reports_in_the_order_chosen_and_a_refused_one_stops_no_other() {
    use crate::remote_source::providers::audible::http::stub::{signing_auth, stub_api};
    let book = (200, r#"{"item":{"title":"Book"}}"#.to_string());
    let refused = (403, r#"{"message":"Refused"}"#.to_string());
    let (api, server) = stub_api(vec![book.clone(), refused.clone(), book, refused]).await;
    let root = tempfile::TempDir::new().expect("temp root");
    let job = TitlesJob {
        auth: &signing_auth(),
        plan: &two_titles(),
        job_id: "job-1",
        job_dir: root.path(),
        tasks: &crate::engine_tasks::EngineTasks::default(),
    };
    let outcome = acquire_titles(&api, job, |_| {}, || false)
        .await
        .expect("both titles settle");
    server.finished().await;
    let reported: Vec<_> = outcome
        .diagnostics
        .iter()
        .map(|diagnostic| diagnostic.title_id.as_deref())
        .collect();
    assert_eq!(reported, [Some("B000000001"), Some("B000000002")]);
}

#[tokio::test]
async fn a_downloaded_title_waiting_for_its_turn_is_removed_when_the_job_is_cancelled() {
    let folders = [(), ()].map(|()| tempfile::TempDir::new().expect("temp root"));
    let (downloaded, waiting) = mpsc::channel(2);
    let mut staged = Vec::new();
    for (index, folder) in folders.iter().enumerate() {
        let (audio, download) = staged_title(folder.path(), Companion::default());
        downloaded
            .try_send((index, Ok(download)))
            .unwrap_or_else(|_| panic!("room for both titles"));
        staged.push(audio);
    }
    drop(downloaded);
    let job = TitlesJob {
        auth: &crate::remote_source::providers::audible::http::stub::signing_auth(),
        plan: &two_titles(),
        job_id: "job-1",
        job_dir: folders[0].path(),
        tasks: &crate::engine_tasks::EngineTasks::default(),
    };
    let screen = Screen::new(|_| {});
    let outcome = unlock_as_they_arrive(&job, waiting, &screen, &|| true).await;
    assert!(matches!(outcome, Err(crate::AppError::Cancellation(_))));
    assert!(staged.iter().all(|audio| !audio.exists()));
}

#[tokio::test]
async fn the_next_download_waits_until_the_finished_one_is_taken_to_be_unlocked() {
    use crate::remote_source::providers::audible::http::stub::{signing_auth, stub_api};
    let book = (200, r#"{"item":{"title":"Book"}}"#.to_string());
    let refused = (403, r#"{"message":"Refused"}"#.to_string());
    let (api, server) = stub_api(vec![book.clone(), refused.clone(), book, refused]).await;
    let root = tempfile::TempDir::new().expect("temp root");
    let auth = signing_auth();
    let plan = two_titles();
    let tasks = crate::engine_tasks::EngineTasks::default();
    let job = TitlesJob {
        auth: &auth,
        plan: &plan,
        job_id: "job-1",
        job_dir: root.path(),
        tasks: &tasks,
    };
    let started = std::sync::Mutex::new(Vec::new());
    let screen = Screen::new(|progress: AcquisitionProgress| {
        let mut started = started.lock().expect("started");
        if started.last() != Some(&progress.current_title_id) {
            started.push(progress.current_title_id);
        }
    });
    let (downloaded, mut waiting) = mpsc::channel(1);
    let unlocks = async {
        while waiting.is_empty() {
            tokio::task::yield_now().await;
        }
        assert_eq!(
            *started.lock().expect("started"),
            [Some("B000000001".to_string())]
        );
        let mut taken = Vec::new();
        while let Some((index, _)) = waiting.recv().await {
            taken.push(index);
        }
        taken
    };
    let (downloads, taken) = tokio::join!(
        download_in_turn(&api, &job, downloaded, &screen, &|| false),
        unlocks
    );
    downloads.expect("both downloads settle");
    server.finished().await;
    assert_eq!(taken, [0, 1]);
}

#[tokio::test]
async fn a_required_pdf_failure_removes_the_downloaded_audio() {
    let root = tempfile::TempDir::new().expect("temp root");
    let audio = root.path().join("Book.m4b");
    std::fs::write(&audio, b"downloaded audio").expect("downloaded audio");
    let request = SupplementalPdfAcquisitionRequest {
        auth: &crate::remote_source::providers::audible::http::stub::signing_auth(),
        include_pdf: true,
        api_pdf_hint_present: true,
        ctx: TitleAcquisitionCtx {
            job_id: "job-1",
            title_id: "B000000001",
            item_dir: root.path(),
            progress_context: TitleProgressContext {
                title_id: "B000000001",
                item_index: 1,
                total_items: 1,
            },
        },
    };
    let staged = stage_with_companion(
        ProvisionalCommittedFile::new(audio),
        Some("Book".to_string()),
        LicensePlan::ImportReady {
            url: "https://cdn.example.test/book.m4b".to_string(),
        },
        request,
        &|| false,
    )
    .await;
    let Err(error) = staged else {
        panic!("a requested advertised PDF that cannot download must fail the title");
    };
    let diagnostic = error.into_diagnostic(Some("B000000001".to_string()));
    assert_eq!(
        diagnostic.kind,
        RemoteAcquisitionFailureKind::SupplementalPdfFailed
    );
    assert!(diagnostic.message.contains("required"));
    assert!(files_under(root.path()).is_empty());
}
