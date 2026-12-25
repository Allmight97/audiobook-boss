use super::*;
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

    let outcome = acquire_one(
        &api,
        &signing_auth(),
        TitleAcquisitionRequest {
            title_id: "B000000001",
            include_pdf: false,
            job_id: "job-1",
            job_dir: root.path(),
            tasks: &crate::engine_tasks::EngineTasks::default(),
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

struct FinalizeFixture {
    root: tempfile::TempDir,
    audio: std::path::PathBuf,
    auth: Auth,
    title_details: AudibleTitleDetails,
    license: LicenseReply,
}

impl FinalizeFixture {
    fn new() -> Self {
        let root = tempfile::TempDir::new().expect("temp root");
        let audio = root.path().join("Book.m4b");
        abb_test_fixtures::media::write_complete_frame_aac(&audio, 440);
        Self {
            root,
            audio,
            auth: crate::remote_source::providers::audible::http::stub::signing_auth(),
            title_details: AudibleTitleDetails {
                title: Some("Book".to_string()),
                supplemental_pdf_url: Some("https://example.test/book.pdf".to_string()),
            },
            license: LicenseReply {
                plan: LicensePlan::ImportReady {
                    url: "https://cdn.example.test/book.m4b".to_string(),
                },
                supplemental_pdf_url: None,
            },
        }
    }

    async fn finalize(&self, include_pdf: bool) -> AudibleAcquisitionResult<AcquiredTitle> {
        finalize_acquired_title(
            FinalizeAcquisitionRequest {
                auth: &self.auth,
                materialized_path: self.audio.clone(),
                purge_diagnostic: None,
                include_pdf,
                title_details: &self.title_details,
                license: &self.license,
                ctx: TitleAcquisitionCtx {
                    job_id: "job-1",
                    title_id: "B000000001",
                    item_dir: self.root.path(),
                    progress_context: TitleProgressContext {
                        title_id: "B000000001",
                        item_index: 1,
                        total_items: 1,
                    },
                },
            },
            &mut |_| {},
            &|| false,
        )
        .await
    }
}

#[tokio::test]
async fn a_required_pdf_failure_removes_the_validated_audio() {
    let fixture = FinalizeFixture::new();

    let error = match fixture.finalize(true).await {
        Ok(_) => panic!("a requested advertised PDF that cannot download must fail the title"),
        Err(error) => error,
    };

    let diagnostic = error.into_diagnostic(Some("B000000001".to_string()));
    assert_eq!(
        diagnostic.kind,
        RemoteAcquisitionFailureKind::SupplementalPdfFailed
    );
    assert!(diagnostic.message.contains("required"));
    assert!(!fixture.audio.exists());
}

#[tokio::test]
async fn a_title_without_a_requested_pdf_keeps_its_validated_audio() {
    let fixture = FinalizeFixture::new();

    let acquired = match fixture.finalize(false).await {
        Ok(acquired) => acquired,
        Err(error) => panic!("{:?}", error.into_app_error()),
    };

    assert!(matches!(
        acquired,
        AcquiredTitle::Ready { assets, diagnostics, .. }
            if assets.is_empty() && diagnostics.is_empty()
    ));
    assert!(fixture.audio.exists());
}
