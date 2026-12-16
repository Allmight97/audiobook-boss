use abb_engine::session::SizeEstimate;

use super::estimate_text;

#[test]
fn size_estimates_read_like_the_title_row() {
    assert_eq!(
        estimate_text(Some(&SizeEstimate::Bytes {
            bytes: 3 * 1024 * 1024
        })),
        Some("Est. ~ 3.0 MB".to_string())
    );
    assert_eq!(
        estimate_text(Some(&SizeEstimate::VariesWithAudio)),
        Some("Size varies with audio".to_string())
    );
    assert_eq!(estimate_text(None), None);
}
