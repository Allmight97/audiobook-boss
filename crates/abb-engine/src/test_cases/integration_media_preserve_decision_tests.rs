use std::fs;
use std::path::Path;

use abb_media_pipeline::audio::{get_file_list_info, AacDecoder};
use abb_test_fixtures::media::ffmpeg;

use super::integration_session_desk::Desk;

fn opus_source(path: &Path, muxer: &str) {
    ffmpeg([
        "-v",
        "error",
        "-y",
        "-f",
        "lavfi",
        "-i",
        "sine=frequency=440:sample_rate=48000:duration=3",
        "-c:a",
        "libopus",
        "-b:a",
        "32k",
        "-f",
        muxer,
        path.to_str().expect("utf8 path"),
    ]);
}

#[tokio::test]
async fn a_source_replaced_after_import_is_read_again_and_exports_its_new_audio() {
    let desk = Desk::new();
    let book = desk
        .audiobook(&desk.root.path().join("library/book.m4b"), 1.0)
        .await;
    desk.import(&book).await;
    fs::remove_file(&book).expect("remove source");
    opus_source(&book, "mp4");

    let operation = desk.export_and_finish().await;
    let output = desk.output_of(&operation);
    let info = get_file_list_info(&[&output], AacDecoder::Auto).expect("inspect export");
    let exported = crate::test_cases::support::audio::probed(&info.files[0]);
    assert!(
        exported.duration > 2.5,
        "the export holds the three-second replacement, not the one-second import: {}",
        exported.duration
    );
}
