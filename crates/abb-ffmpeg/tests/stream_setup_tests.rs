use abb_ffmpeg::{
    encoder_takes_options, has_decoder, has_decoder_named, has_encoder, CodecId, Error, Input,
    Output, SecretOptions, Step, Tags, Text,
};
use tempfile::TempDir;

fn tags(pairs: &[(&str, &str)]) -> Tags {
    let mut tags = Tags::default();
    for (key, value) in pairs {
        tags.push(key, value, Step::SetTags).expect("tag");
    }
    tags
}

#[test]
fn a_stream_that_does_not_exist_is_a_typed_error_and_the_dropped_output_leaves_no_file() {
    let dir = TempDir::new().expect("dir");
    let path = dir.path().join("dropped.m4a");
    let mut output = Output::create(&path, "mp4").expect("create");

    let error = output
        .restate_stream_sample_clock(3, 48_000)
        .expect_err("no stream 3");
    drop(output);

    assert!(
        matches!(error, Error::MissingStream { index: 3, .. }),
        "{error:?}"
    );
    assert!(!path.exists());
}

#[test]
fn a_build_reports_the_codecs_it_has_and_the_options_they_take() {
    let options = |pairs: &[(&str, &str)]| {
        let mut options = Tags::default();
        for (key, value) in pairs {
            options.push(key, value, Step::OpenEncoder).expect("option");
        }
        options
    };

    assert!(has_decoder(CodecId::AAC));
    assert!(!has_decoder(CodecId::NONE));
    assert!(has_decoder_named("aac"));
    assert!(!has_decoder_named("no_such_decoder"));
    assert!(has_encoder("aac"));
    assert!(!has_encoder("no_such_encoder"));
    assert!(encoder_takes_options(
        "aac",
        &options(&[("aac_coder", "nmr")])
    ));
    assert!(!encoder_takes_options(
        "aac",
        &options(&[("aac_coder", "no_such_coder")])
    ));
    assert!(!encoder_takes_options(
        "aac",
        &options(&[("no_such_option", "1")])
    ));
    assert!(!encoder_takes_options("no_such_encoder", &Tags::default()));
}

#[test]
fn a_tag_is_found_whatever_the_case_of_its_key() {
    let tags = tags(&[("iTunSMPB", " 00000000 00000840"), ("title", "Book")]);

    assert_eq!(
        tags.get("ITUNSMPB").map(Text::display).as_deref(),
        Some(" 00000000 00000840")
    );
    assert_eq!(
        tags.get("Title").map(Text::display).as_deref(),
        Some("Book")
    );
    assert!(tags.get("album").is_none());
}

#[test]
fn an_error_names_an_operating_system_failure_apart_from_ffmpegs_own() {
    let dir = TempDir::new().expect("dir");
    let missing = match Input::open(&dir.path().join("missing.m4b"), &SecretOptions::default()) {
        Ok(_) => panic!("the input opened"),
        Err(error) => error,
    };
    let junk = dir.path().join("junk.m4b");
    std::fs::write(&junk, vec![0x5a_u8; 4096]).expect("write junk");
    let invalid = match Input::open(&junk, &SecretOptions::default()) {
        Ok(_) => panic!("the input opened"),
        Err(error) => error,
    };

    assert!(missing.os_error().is_some(), "{missing:?}");
    assert_eq!(invalid.os_error(), None, "{invalid:?}");
    assert!(invalid.is_invalid_data(), "{invalid:?}");
}
