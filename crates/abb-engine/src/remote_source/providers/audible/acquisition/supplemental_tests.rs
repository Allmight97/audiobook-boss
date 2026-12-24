use super::super::TitleProgressContext;
use super::*;
use crate::remote_source::providers::audible::license_plan::LicensePlan;
use crate::remote_source::providers::audible::tests::fixture_auth;
use crate::remote_source::RemoteAcquisitionFailureKind;

fn materialized_source_file(path: std::path::PathBuf) -> MaterializedSourceFile {
    MaterializedSourceFile {
        input_id: "input-1".to_string(),
        title_id: "B000000001".to_string(),
        path,
        size_bytes: b"audio-bytes".len() as u64,
    }
}

#[tokio::test]
async fn a_requested_pdf_audible_does_not_offer_is_reported_without_failing_the_title() {
    let root = tempfile::TempDir::new().expect("temp root");
    let mut auth = fixture_auth();
    auth.device_registration.store_authentication_cookie.clear();
    let file = materialized_source_file(root.path().join("Book.m4b"));

    let (assets, diagnostics) = download_if_requested(
        SupplementalPdfAcquisitionRequest {
            auth: &auth,
            file: &file,
            title_name: Some("Book"),
            include_pdf: true,
            api_pdf_hint_present: false,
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
        },
        &|| false,
    )
    .await
    .expect("requested but absent Supplemental PDF should not fail");

    assert!(assets.is_empty());
    assert_eq!(
        diagnostics
            .iter()
            .map(|diagnostic| (&diagnostic.kind, diagnostic.title_id.as_deref()))
            .collect::<Vec<_>>(),
        vec![(
            &RemoteAcquisitionFailureKind::SupplementalPdfUnavailable,
            Some("B000000001")
        )],
        "the user learns the requested PDF was not offered"
    );
}

#[test]
fn supplemental_pdf_hint_needs_a_request_and_either_pdf_url() {
    for (requested, title_url, license_url, expected) in [
        (true, Some(()), None, true),
        (true, None, Some(()), true),
        (true, None, None, false),
        (false, Some(()), Some(()), false),
    ] {
        let details = AudibleTitleDetails {
            title: Some("Remote Book".to_string()),
            supplemental_pdf_url: title_url
                .map(|()| "https://metadata.example.test/book.pdf".to_string()),
        };
        let license = LicenseReply {
            plan: LicensePlan::ImportReady {
                url: "https://cdn.example.test/book.m4b".to_string(),
            },
            supplemental_pdf_url: license_url
                .map(|()| "https://license.example.test/book.pdf".to_string()),
        };

        assert_eq!(
            hint_present_for_acquisition(requested, &details, &license),
            expected
        );
    }
}

#[test]
fn a_companion_pdf_belongs_to_the_audio_file_it_was_downloaded_with() {
    let file = materialized_source_file(std::path::PathBuf::from("/staged/Book.m4b"));
    let pdf = StagedPdf {
        path: std::path::PathBuf::from("/staged/companion.pdf"),
        size_bytes: 8,
        sha256: "digest".into(),
    };

    let asset = companion_asset(&file, Some("Being You: A New Science"), pdf);

    assert_eq!(asset.input_id, "input-1");
    assert_eq!(asset.title_id, "B000000001");
    assert_eq!(asset.path, std::path::Path::new("/staged/companion.pdf"));
}
