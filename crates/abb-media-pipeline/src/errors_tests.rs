use super::*;
use std::path::Path;

#[test]
fn a_cancellation_keeps_its_own_code() {
    let envelope: AppErrorEnvelope = MediaError::cancelled().into();

    assert_eq!(envelope.code, AppErrorCode::ProcessingCancelled);
}

#[test]
fn user_facing_paths_show_only_their_last_name() {
    for (input, expected) in [
        (
            "/Users/example/Documents/private/library/book.mp3",
            "book.mp3",
        ),
        ("/Users/example/Documents/private/library", "library"),
        ("", "[path]"),
    ] {
        assert_eq!(
            sanitize_path_for_display(Path::new(input)),
            expected,
            "{input:?}"
        );
        assert_eq!(sanitize_path_str_for_display(input), expected, "{input:?}");
    }
}
