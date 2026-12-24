use super::media_fixtures::{run_planned_title, single_title_payload, MediaLane};
use super::support::encoders::native_encoder_settings;
use crate::audio::{
    get_file_list_info, AacDecoder, AudioIntent, OutputAudio, SampleRateConfig, TitleAudioRequest,
};
use crate::metadata::{read_metadata, save_metadata_intent, MetadataIntentPatch, PatchOp};
use abb_test_fixtures::media::{assert_ffprobe_tag, ffprobe_format_tags, write_sine_mp3_with};
use abb_test_fixtures::mp4_atoms::{append_ilst_items, mp4_fourcc_data, mp4_fourcc_utf8};
use abb_test_fixtures::wav::{riff_inam_bytes, write_wav_with_raw_title};
use std::path::{Path, PathBuf};
use tempfile::TempDir;

const LATIN1_TITLE: &[u8] = b"Caf\xe9 Noir";
const DISPLAYED_TITLE: &str = "Caf\u{e9} Noir";

fn write_mp3_with_only_an_id3v1_title(path: &Path, title: &[u8]) {
    write_sine_mp3_with(path, 1.0, 440.0, &["-b:a", "64k"]);
    let written = std::fs::read(path).expect("read the MP3");
    let id3v2_len = if written.starts_with(b"ID3") {
        10 + written[6..10]
            .iter()
            .fold(0usize, |size, byte| (size << 7) | usize::from(byte & 0x7f))
    } else {
        0
    };
    let mut tag = vec![0u8; 128];
    tag[..3].copy_from_slice(b"TAG");
    tag[3..3 + title.len()].copy_from_slice(title);
    tag[127] = 255;
    let mut bytes = written[id3v2_len..].to_vec();
    bytes.extend(tag);
    std::fs::write(path, bytes).expect("write the MP3 with only an ID3v1 tag");
}

#[test]
fn a_wav_title_that_is_not_utf8_reads_as_latin1() {
    let dir = TempDir::new().expect("workspace");
    let wav = dir.path().join("book.wav");
    write_wav_with_raw_title(&wav, LATIN1_TITLE);

    let metadata = read_metadata(&wav).expect("read the WAV");
    assert_eq!(metadata.title.as_deref(), Some(DISPLAYED_TITLE));

    let info = get_file_list_info(std::slice::from_ref(&wav), AacDecoder::Auto).expect("probe");
    assert_eq!(
        info.files[0].tag_title.as_deref(),
        Some(DISPLAYED_TITLE),
        "the import list shows the same title"
    );
}

#[test]
fn an_mp3_id3v1_title_that_is_not_utf8_reads_as_latin1() {
    let dir = TempDir::new().expect("workspace");
    let mp3 = dir.path().join("book.mp3");
    write_mp3_with_only_an_id3v1_title(&mp3, LATIN1_TITLE);

    let metadata = read_metadata(&mp3).expect("read the MP3");
    assert_eq!(metadata.title.as_deref(), Some(DISPLAYED_TITLE));
}

#[test]
fn saving_another_field_keeps_the_original_title_bytes() {
    let dir = TempDir::new().expect("workspace");
    let wav = dir.path().join("book.wav");
    write_wav_with_raw_title(&wav, LATIN1_TITLE);

    save_metadata_intent(
        &wav,
        &MetadataIntentPatch {
            artist: Some(PatchOp::Set("New Author".to_string())),
            ..Default::default()
        },
    )
    .expect("save the artist");

    assert_eq!(riff_inam_bytes(&wav), LATIN1_TITLE);
    let metadata = read_metadata(&wav).expect("reread");
    assert_eq!(metadata.artist.as_deref(), Some("New Author"));
    assert_eq!(metadata.title.as_deref(), Some(DISPLAYED_TITLE));
}

#[tokio::test]
async fn an_export_of_a_latin1_titled_file_writes_the_title_as_that_text() {
    let dir = TempDir::new().expect("workspace");
    let wav = dir.path().join("book.wav");
    write_wav_with_raw_title(&wav, LATIN1_TITLE);
    let imported = read_metadata(&wav).expect("read the WAV");
    let lane = MediaLane::for_inputs(vec![wav]);

    let output = lane.process(Some(imported)).await;

    assert_ffprobe_tag(&ffprobe_format_tags(&output), "title", DISPLAYED_TITLE);
    let metadata = read_metadata(&output).expect("reread");
    assert_eq!(metadata.title.as_deref(), Some(DISPLAYED_TITLE));
}

const UNTAGGED_M4B: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/support/untagged.m4b");
const HALF_A_SURROGATE_PAIR: &[u8] = &[0, b'O', 0, b'K', 0xd8, 0x00, b'!'];

fn m4b_with_undecodable_text(dir: &Path) -> PathBuf {
    let path = dir.join("book.m4b");
    std::fs::copy(UNTAGGED_M4B, &path).expect("copy the untagged M4B");
    append_ilst_items(
        &path,
        &[
            mp4_fourcc_data(*b"\xa9nam", 1, LATIN1_TITLE),
            mp4_fourcc_utf8(*b"\xa9ART", "Good Author"),
            mp4_fourcc_data(*b"\xa9cmt", 2, HALF_A_SURROGATE_PAIR),
        ],
    );
    path
}

fn holds(path: &Path, text: &[u8]) -> bool {
    std::fs::read(path)
        .expect("read the file")
        .windows(text.len())
        .any(|bytes| bytes == text)
}

#[test]
fn an_m4b_with_undecodable_text_reads_and_keeps_those_bytes_until_they_are_edited() {
    let dir = TempDir::new().expect("workspace");
    let m4b = m4b_with_undecodable_text(dir.path());
    let info = get_file_list_info(std::slice::from_ref(&m4b), AacDecoder::Auto).expect("probe");
    assert_eq!(info.files[0].tag_title.as_deref(), Some(DISPLAYED_TITLE));
    let metadata = read_metadata(&m4b).expect("read the M4B");
    assert_eq!(metadata.title.as_deref(), Some(DISPLAYED_TITLE));
    assert_eq!(metadata.artist.as_deref(), Some("Good Author"));
    assert_eq!(metadata.comment.as_deref(), Some("OK\u{fffd}"));

    let patch = MetadataIntentPatch {
        artist: Some(PatchOp::Set("New Author".to_string())),
        ..Default::default()
    };
    save_metadata_intent(&m4b, &patch).expect("save the artist");

    let saved = read_metadata(&m4b).expect("reread");
    assert_eq!(saved.artist.as_deref(), Some("New Author"));
    assert_eq!(saved.title.as_deref(), Some(DISPLAYED_TITLE));
    assert!(holds(&m4b, LATIN1_TITLE));
    assert!(holds(&m4b, HALF_A_SURROGATE_PAIR));

    let patch = MetadataIntentPatch {
        title: Some(PatchOp::Set("Caf\u{e9} Blanc".to_string())),
        ..Default::default()
    };
    save_metadata_intent(&m4b, &patch).expect("save the title");

    assert!(!holds(&m4b, LATIN1_TITLE));
    assert!(holds(&m4b, HALF_A_SURROGATE_PAIR));
    let edited = read_metadata(&m4b).expect("reread");
    assert_eq!(edited.title.as_deref(), Some("Caf\u{e9} Blanc"));
}

#[tokio::test]
async fn an_m4b_with_undecodable_text_exports_encoded_and_preserved() {
    let dir = TempDir::new().expect("workspace");
    let m4b = m4b_with_undecodable_text(dir.path());
    for intent in [AudioIntent::Encode, AudioIntent::Preserve] {
        let work = dir.path().join(format!("{intent:?}"));
        let payload = single_title_payload(
            &m4b,
            &work.join("out"),
            TitleAudioRequest {
                output: OutputAudio::M4b {
                    settings: native_encoder_settings(),
                },
                intent,
                sample_rate: SampleRateConfig::Auto,
            },
        );

        let (output, _) = run_planned_title(payload, None, &work.join("work"))
            .await
            .unwrap_or_else(|error| panic!("{intent:?}: {error}"));

        let metadata = read_metadata(&output).expect("reread");
        assert_eq!(metadata.title.as_deref(), Some(DISPLAYED_TITLE));
        assert_eq!(metadata.artist.as_deref(), Some("Good Author"));
        assert_eq!(
            holds(&output, LATIN1_TITLE),
            intent == AudioIntent::Preserve,
            "{intent:?}"
        );
    }
}
