use abb_audible_core::DemuxerOption;
use secrecy::ExposeSecret;
use tempfile::TempDir;

use super::super::decrypt::{stream_copy, CopyControl};
use crate::test_cases::encrypted_audible_books::{books, AAXC_IV_HEX, AAX_ACTIVATION_HEX};

fn option(name: &'static str, value: &str) -> DemuxerOption {
    DemuxerOption {
        name,
        value: secrecy::SecretString::from(value.to_string()),
    }
}

#[test]
fn a_key_of_the_wrong_shape_fails_at_open_and_leaves_no_partial() {
    let dir = TempDir::new().expect("dir");
    let cases = [
        (
            "aaxc odd hex",
            books().aaxc.as_path(),
            vec![
                option("audible_key", "000"),
                option("audible_iv", AAXC_IV_HEX),
            ],
        ),
        (
            "aax short activation",
            books().aax.as_path(),
            vec![option("activation_bytes", "1ceb00")],
        ),
        (
            "unknown option",
            books().aax.as_path(),
            vec![
                option("activation_bytes", AAX_ACTIVATION_HEX),
                option("no_such_option", "1"),
            ],
        ),
    ];
    for (name, input, options) in cases {
        let partial = dir.path().join(format!("{name}.m4b"));

        let result = stream_copy(input, &partial, &options, &CopyControl::default());

        let message = result.expect_err(name).to_string();
        assert!(
            message.contains("opening the download"),
            "{name}: {message}"
        );
        assert!(!partial.exists(), "{name}: no partial");
        assert!(!message.contains('/'), "{name}: no path");
        for value in options.iter().map(|o| o.value.expose_secret().to_string()) {
            assert!(
                value.len() < 2 || !message.contains(&value),
                "{name}: no option value"
            );
        }
    }
}
