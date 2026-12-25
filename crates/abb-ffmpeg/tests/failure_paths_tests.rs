use abb_ffmpeg::{Error, Input, Output, SecretOptions, Step};
use tempfile::TempDir;

fn open_error(path: &std::path::Path, options: &SecretOptions) -> Error {
    match Input::open(path, options) {
        Ok(_) => panic!("the input opened"),
        Err(error) => error,
    }
}

#[test]
fn an_input_that_is_not_media_is_an_open_error() {
    let dir = TempDir::new().expect("dir");
    let junk = dir.path().join("junk.aax");
    std::fs::write(&junk, vec![0x5a_u8; 4096]).expect("write junk");
    let mut options = SecretOptions::default();
    options
        .push("activation_bytes", "1ceb00da")
        .expect("option");

    let error = open_error(&junk, &options);

    assert!(
        matches!(
            error,
            Error::Ffmpeg {
                step: Step::OpenInput,
                ..
            }
        ),
        "{error:?}"
    );
    assert!(
        !error.to_string().contains("1ceb00da"),
        "no option value in {error}"
    );
}

#[test]
fn an_option_value_with_a_nul_is_refused_without_echoing_it() {
    let mut options = SecretOptions::default();

    let error = options
        .push("audible_key", "00\0secret")
        .expect_err("refused");

    assert_eq!(
        error,
        Error::NulInText {
            step: Step::OpenInput
        }
    );
    assert!(!error.to_string().contains("secret"));
}

#[test]
fn an_output_that_cannot_be_opened_is_an_open_error_and_keeps_the_file_already_there() {
    let dir = TempDir::new().expect("dir");
    let output = dir.path().join("book.m4b");
    std::fs::write(&output, b"a book the user already had").expect("existing book");
    let mut permissions = std::fs::metadata(&output).expect("metadata").permissions();
    permissions.set_readonly(true);
    std::fs::set_permissions(&output, permissions).expect("make read-only");

    let error = match Output::create(&output, "mp4") {
        Ok(_) => panic!("the output opened"),
        Err(error) => error,
    };

    assert!(
        matches!(
            error,
            Error::Ffmpeg {
                step: Step::OpenOutputFile,
                ..
            }
        ),
        "{error:?}"
    );
    assert_eq!(
        std::fs::read(&output).expect("the existing book"),
        b"a book the user already had"
    );
}

#[test]
fn an_unknown_muxer_is_a_create_error_and_leaves_no_file() {
    let dir = TempDir::new().expect("dir");
    let output = dir.path().join("book.m4b");

    let error = match Output::create(&output, "no-such-muxer") {
        Ok(_) => panic!("the output opened"),
        Err(error) => error,
    };

    assert!(
        matches!(
            error,
            Error::Ffmpeg {
                step: Step::CreateOutput,
                ..
            }
        ),
        "{error:?}"
    );
    assert!(!output.exists());
}

#[test]
fn an_output_dropped_before_its_header_removes_its_file() {
    let dir = TempDir::new().expect("dir");
    let path = dir.path().join("book.m4b");
    let output = Output::create(&path, "mp4").expect("create");
    assert!(path.exists(), "FFmpeg opened the file");

    drop(output);

    assert!(!path.exists());
}
