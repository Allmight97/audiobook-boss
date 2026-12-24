use super::*;
use serde_json::json;

#[test]
fn library_items_map_to_their_availability() {
    use RemoteTitleAvailabilityStatus::{Available, CatalogOnly, ProviderUnavailable, Revoked};
    for (item, status, acquirable) in [
        (json!({}), Available, true),
        (
            json!({"is_playable": false, "is_listenable": true, "is_ayce": true}),
            CatalogOnly,
            false,
        ),
        (json!({"is_playable": false}), ProviderUnavailable, false),
        (
            json!({"status": "Revoked", "is_playable": false}),
            Revoked,
            false,
        ),
    ] {
        let mut listed = item.clone();
        listed["asin"] = json!("B000000001");

        let titles = parse_library_titles(&json!({ "items": [listed] }));

        assert_eq!(titles.len(), 1, "{item}");
        assert_eq!(titles[0].availability.status, status, "{item}");
        assert_eq!(titles[0].availability.acquirable, acquirable, "{item}");
    }
}

#[test]
fn a_library_item_keeps_its_names_cover_and_pdf_flag() {
    let titles = parse_library_titles(&json!({
        "items": [{
            "asin": "B000000001",
            "title": "Remote Book",
            "authors": [{"name": "Author One"}],
            "narrators": [{"name": "Narrator One"}],
            "product_images": {"500": "https://example.test/cover.jpg"},
            "details": {"pdf_url": "https://example.test/supplement.pdf"}
        }]
    }));

    assert_eq!(titles[0].title, "Remote Book");
    assert_eq!(titles[0].authors, ["Author One"]);
    assert_eq!(titles[0].narrators, ["Narrator One"]);
    assert_eq!(
        titles[0].cover,
        Some(crate::session::cover_remote_address(
            "https://example.test/cover.jpg"
        ))
    );
    assert!(titles[0].supplemental_pdf_available);
}
