use super::*;
use serde_json::json;

#[test]
fn audio_url_priority_survives_competing_branches_and_empty_candidates() {
    let book = "https://cdn.example.test/book.aaxc";
    for response in [
        json!({"a": {"url": "https://cdn.example.test/cover.jpg"},
            "z": {"content_url": book}, "license": "voucher"}),
        json!({"url": "https://cdn.example.test/sample.m4b",
            "content_license": {"content_metadata": {"content_url": {"offline_url": book}}},
            "license": "voucher"}),
        json!({"a": {"content_url": ""}, "z": [{"content_url": book}],
            "license": "voucher"}),
    ] {
        let facts = license_facts_from_value(&response);
        assert_eq!(facts.content_url.as_deref(), Some(book));
        assert_eq!(
            choose_acquisition_strategy(&facts),
            AcquisitionStrategy::DownloadThenDecryptAaxc
        );
    }
    let fallback = license_facts_from_value(&json!({
        "content_url": "", "nested": {"url": "https://cdn.example.test/book.m4b"}
    }));
    assert_eq!(
        choose_acquisition_strategy(&fallback),
        AcquisitionStrategy::DownloadImportReady
    );
}

#[test]
fn content_url_extension_without_drm_picks_the_strategy() {
    for (url, expected) in [
        (
            "https://cdn.example.test/book.m4a?Signature=x",
            AcquisitionStrategy::DownloadImportReady,
        ),
        (
            "https://cdn.example.test/book.aax",
            AcquisitionStrategy::DownloadThenDecryptAax,
        ),
        (
            "https://cdn.example.test/book.pdf",
            AcquisitionStrategy::ProviderProtocolFailed,
        ),
        (
            "https://cdn.example.test/book.bin",
            AcquisitionStrategy::ProviderProtocolFailed,
        ),
    ] {
        let facts = license_facts_from_value(&json!({ "content_url": url }));
        assert_eq!(choose_acquisition_strategy(&facts), expected, "{url}");
    }
}

#[test]
fn every_alias_of_a_reply_fact_is_read() {
    for (pdf_key, license_key, asin_key) in [
        ("pdf_url", "license_response", "asin"),
        ("pdfUrl", "licenseResponse", "Asin"),
    ] {
        let facts = license_facts_from_value(&json!({
            "content_license": { asin_key: "B000000001", license_key: "blob" },
            "details": { pdf_key: "https://cdn.example.test/book.pdf" }
        }));
        assert_eq!(
            facts.supplemental_pdf_url.as_deref(),
            Some("https://cdn.example.test/book.pdf"),
            "{pdf_key}"
        );
        assert!(facts.license_response_present, "{license_key}");
        assert!(facts.asin_present, "{asin_key}");
    }
    for key in [
        "content_url",
        "contentUrl",
        "download_url",
        "downloadUrl",
        "offline_url",
        "offlineUrl",
        "url",
    ] {
        let facts = license_facts_from_value(
            &json!({ "a": [{ key: "https://cdn.example.test/book.aax" }] }),
        );
        assert_eq!(
            facts.content_url.as_deref(),
            Some("https://cdn.example.test/book.aax"),
            "{key}"
        );
    }
}
