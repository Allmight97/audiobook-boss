use super::*;

#[test]
fn supplemental_pdf_display_file_name_sanitizes_path_hostile_title() {
    let file_name = supplemental_pdf_display_file_name(Some("../../bad,title?"), "B000000001");

    assert_eq!(file_name, "bad - title - Supplemental PDF.pdf");
}

#[test]
fn remote_materialized_filename_stem_sanitizes_titles_and_falls_back_to_title_ref() {
    assert_eq!(
        remote_materialized_filename_stem(
            Some("Secure Love: Create a Relationship That Lasts a Lifetime"),
            "B000000001",
        ),
        "Secure Love - Create a Relationship That Lasts a Lifetime"
    );

    for title in [Some("../"), None] {
        assert_eq!(
            remote_materialized_filename_stem(title, "../../account-title"),
            "Audible ab21299b04ed"
        );
    }
}

#[test]
fn a_long_multibyte_title_is_cut_between_characters_within_180_bytes() {
    let title = format!("a{}", "é".repeat(100));

    assert_eq!(
        remote_materialized_filename_stem(Some(&title), "B000000001"),
        format!("a{}", "é".repeat(89))
    );
}

#[test]
fn title_ref_is_stable_and_hides_raw_id() {
    assert_eq!(title_ref("../../account-title"), "ab21299b04ed");
}
