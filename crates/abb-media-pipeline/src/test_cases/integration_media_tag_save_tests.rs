use super::media_fixtures::{audio_packet_bytes, picture_payloads, MediaLane};
use crate::audio::{get_file_list_info, AacDecoder};
use crate::metadata::{
    read_audio_cover_thumbnail, read_metadata, remux_preserved_audio_container,
    save_metadata_intent, AudiobookMetadata, ChapterSpec, MetadataIntentPatch, PatchOp,
};
use abb_test_fixtures::media::{ffmpeg, minimal_jpg_bytes, write_sine_mp3};
use abb_test_fixtures::wav::write_sine_wav;
use image::{GenericImageView, ImageFormat};
use std::fs;
use std::path::Path;
use tempfile::TempDir;

const UNTAGGED_M4B: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/support/untagged.m4b");

#[test]
fn repeated_mp4_contributors_remain_visible_and_survive_unrelated_edits() {
    let dir = TempDir::new().expect("temp dir");
    let output = dir.path().join("book.m4b");
    fs::copy(UNTAGGED_M4B, &output).expect("copy");
    let mut tag = crate::metadata::mp4::read_tag(&output).expect("fixture value");
    tag.set_all(
        crate::metadata::mp4::AtomIdent::Fourcc(crate::metadata::mp4::ilst::ARTIST_ATOM),
        vec![
            crate::metadata::mp4::AtomData::Utf8("First Author".to_string()),
            crate::metadata::mp4::AtomData::Utf8("Second Author".to_string()),
        ],
    );
    tag.set_all(
        crate::metadata::mp4::AtomIdent::Fourcc(crate::metadata::mp4::ilst::ALBUM_ARTIST_ATOM),
        vec![
            crate::metadata::mp4::AtomData::Utf8("First Album Author".to_string()),
            crate::metadata::mp4::AtomData::Utf8("Second Album Author".to_string()),
        ],
    );
    tag.set_all(
        crate::metadata::mp4::AtomIdent::Fourcc(crate::metadata::mp4::ilst::COMPOSER_ATOM),
        vec![
            crate::metadata::mp4::AtomData::Utf8("First Narrator".to_string()),
            crate::metadata::mp4::AtomData::Utf8("Second Narrator".to_string()),
        ],
    );
    crate::metadata::mp4::write_tag(&output, &tag).expect("fixture value");

    let metadata = read_metadata(&output).expect("fixture value");
    assert_eq!(
        metadata.artist.as_deref(),
        Some("First Author;Second Author")
    );
    assert_eq!(
        metadata.composer.as_deref(),
        Some("First Narrator;Second Narrator")
    );
    let imported = get_file_list_info(&[&output], AacDecoder::Auto).expect("fixture value");
    assert_eq!(imported.files[0].artist, metadata.artist);

    save_metadata_intent(
        &output,
        &MetadataIntentPatch {
            title: Some(PatchOp::Set("Retitled".into())),
            ..Default::default()
        },
    )
    .expect("fixture value");
    let mut tag = crate::metadata::mp4::read_tag(&output).expect("fixture value");
    assert_eq!(
        tag.fourcc_strings(crate::metadata::mp4::ilst::ARTIST_ATOM)
            .collect::<Vec<_>>(),
        ["First Author", "Second Author"]
    );
    assert_eq!(
        tag.fourcc_strings(crate::metadata::mp4::ilst::ALBUM_ARTIST_ATOM)
            .collect::<Vec<_>>(),
        ["First Album Author", "Second Album Author"]
    );
    assert_eq!(
        tag.fourcc_strings(crate::metadata::mp4::ilst::COMPOSER_ATOM)
            .collect::<Vec<_>>(),
        ["First Narrator", "Second Narrator"]
    );

    tag.remove_fourcc(crate::metadata::mp4::ilst::ARTIST_ATOM);
    crate::metadata::mp4::write_tag(&output, &tag).expect("fixture value");
    assert_eq!(
        read_metadata(&output)
            .expect("fixture value")
            .artist
            .as_deref(),
        Some("First Album Author;Second Album Author")
    );
}

#[test]
fn failed_remux_save_leaves_source_bytes_and_no_temporary_residue() {
    let dir = TempDir::new().expect("temp dir");
    let source = dir.path().join("book.wav");
    write_sine_wav(&source, 0.5, 440.0);
    let before = fs::read(&source).expect("read source");

    let patch = MetadataIntentPatch {
        title: Some(PatchOp::Set("Retitled".to_string())),
        cover_art: Some(PatchOp::Set(minimal_jpg_bytes())),
        ..Default::default()
    };
    save_metadata_intent(&source, &patch).expect_err("WAV cannot carry explicit cover art");

    assert_eq!(fs::read(&source).expect("reread source"), before);
    let residue: Vec<_> = fs::read_dir(dir.path())
        .expect("list dir")
        .map(|entry| entry.expect("entry").file_name())
        .filter(|name| name != "book.wav")
        .collect();
    assert!(residue.is_empty(), "unexpected residue: {residue:?}");
}

#[test]
fn an_mp3_save_keeps_a_gif_bmp_tiff_or_webp_cover() {
    let dir = TempDir::new().expect("temp dir");
    let mut webp = Vec::new();
    image::DynamicImage::new_rgb8(5, 3)
        .write_to(&mut std::io::Cursor::new(&mut webp), ImageFormat::WebP)
        .expect("encode WebP fixture");
    fs::write(dir.path().join("cover.webp"), webp).expect("write WebP fixture");
    for extension in ["gif", "bmp", "tiff"] {
        let picture = dir.path().join(format!("cover.{extension}"));
        ffmpeg([
            "-hide_banner",
            "-loglevel",
            "error",
            "-f",
            "lavfi",
            "-i",
            "color=c=red:s=5x3",
            "-frames:v",
            "1",
            "-y",
            picture.to_str().expect("utf8 path"),
        ]);
    }
    let retitle = MetadataIntentPatch {
        title: Some(PatchOp::Set("Retitled".to_string())),
        ..Default::default()
    };
    for extension in ["gif", "bmp", "tiff", "webp"] {
        let picture = dir.path().join(format!("cover.{extension}"));
        let path = dir.path().join(format!("{extension}.mp3"));
        ffmpeg([
            "-hide_banner",
            "-loglevel",
            "error",
            "-f",
            "lavfi",
            "-i",
            "sine=d=1",
            "-i",
            picture.to_str().expect("utf8 path"),
            "-map",
            "0",
            "-map",
            "1",
            "-c:a",
            "libmp3lame",
            "-c:v",
            "copy",
            "-disposition:v",
            "attached_pic",
            "-y",
            path.to_str().expect("utf8 path"),
        ]);
        let pictures = picture_payloads(&path);
        assert_eq!(pictures.len(), 1, "{extension} fixture");

        save_metadata_intent(&path, &retitle).expect(extension);

        assert_eq!(picture_payloads(&path), pictures, "{extension} save");
    }
}

#[test]
fn a_save_retitles_a_wav() {
    let dir = TempDir::new().expect("temp dir");
    let path = dir.path().join("book.wav");
    write_sine_wav(&path, 1.0, 440.0);
    let audio = audio_packet_bytes(&path);

    save_metadata_intent(
        &path,
        &MetadataIntentPatch {
            title: Some(PatchOp::Set("Retitled".to_string())),
            ..Default::default()
        },
    )
    .expect("save");

    assert_eq!(
        read_metadata(&path).expect("reread").title.as_deref(),
        Some("Retitled")
    );
    assert_eq!(audio_packet_bytes(&path), audio);
}

fn write_sine_adts(path: &Path) {
    ffmpeg([
        "-hide_banner",
        "-loglevel",
        "error",
        "-f",
        "lavfi",
        "-i",
        "sine=d=1",
        "-c:a",
        "aac",
        "-f",
        "adts",
        "-y",
        path.to_str().expect("utf8 path"),
    ]);
}

#[test]
fn a_save_of_a_title_on_raw_aac_fails_and_leaves_the_file_unchanged() {
    let dir = TempDir::new().expect("temp dir");
    let path = dir.path().join("book.aac");
    write_sine_adts(&path);
    let bytes = fs::read(&path).expect("read source");

    let error = save_metadata_intent(
        &path,
        &MetadataIntentPatch {
            title: Some(PatchOp::Set("Retitled".to_string())),
            ..Default::default()
        },
    )
    .expect_err("raw AAC cannot hold a title");

    assert!(
        error.to_string().contains(
            "Raw AAC (.aac) files can't hold tags. Export the title to M4B to keep them."
        ),
        "{error}"
    );
    assert_eq!(fs::read(&path).expect("reread"), bytes);
}

#[test]
fn a_container_change_carries_an_mka_png_cover_into_m4b_as_png() {
    let dir = TempDir::new().expect("temp dir");
    let mut png = Vec::new();
    image::DynamicImage::new_rgb8(4, 4)
        .write_to(&mut std::io::Cursor::new(&mut png), ImageFormat::Png)
        .expect("encode PNG fixture");
    let cover = dir.path().join("cover.png");
    fs::write(&cover, &png).expect("write PNG fixture");
    let path = dir.path().join("book.mka");
    ffmpeg([
        "-hide_banner",
        "-loglevel",
        "error",
        "-f",
        "lavfi",
        "-i",
        "sine=d=1",
        "-c:a",
        "aac",
        "-attach",
        cover.to_str().expect("utf8 path"),
        "-metadata:s:t:0",
        "mimetype=image/png",
        "-metadata:s:t:0",
        "filename=cover.png",
        "-y",
        path.to_str().expect("utf8 path"),
    ]);

    remux_preserved_audio_container(&path, "m4b", &[]).expect("container change");

    assert_eq!(picture_payloads(&path), [(abb_ffmpeg::CodecId::PNG, png)]);
}

#[test]
fn a_chapter_repair_translates_tags_stored_outside_an_itunes_list() {
    let dir = TempDir::new().expect("temp dir");
    for (layout, options) in [
        ("keys", ["-f", "mp4", "-movflags", "use_metadata_tags"]),
        ("quicktime", ["-f", "mov", "-movflags", "faststart"]),
    ] {
        let path = dir.path().join(format!("{layout}.m4b"));
        let input = ["-v", "error", "-f", "lavfi", "-i", "sine=d=1", "-c:a"];
        let tags = ["aac", "-metadata", "title=Kept"];
        ffmpeg(
            input
                .into_iter()
                .chain(tags)
                .chain(options)
                .chain([path.to_str().expect("utf8 path")]),
        );
        let chapters = [ChapterSpec {
            title: Some("One".to_string()),
            start_ms: 0,
            end_ms: 500,
        }];

        remux_preserved_audio_container(&path, "m4b", &chapters).expect("chapter repair");

        let read = read_metadata(&path).expect("reread");
        assert_eq!(read.title.as_deref(), Some("Kept"), "{layout}");
    }
}

#[tokio::test]
async fn embedded_cover_thumbnail_is_bounded_jpeg_and_coverless_artifact_returns_none() {
    let covered_lane = MediaLane::with_fixtures(&[1.0]);
    let mut metadata = AudiobookMetadata::new();
    metadata.cover_art = Some(minimal_jpg_bytes());
    let covered_output = covered_lane.process(Some(metadata)).await;

    let thumbnail = read_audio_cover_thumbnail(&covered_output)
        .expect("read embedded cover thumbnail")
        .expect("covered artifact should return a thumbnail");
    let decoded = image::load_from_memory(&thumbnail).expect("thumbnail should decode");
    assert_eq!(
        image::guess_format(&thumbnail).expect("thumbnail format should be detectable"),
        ImageFormat::Jpeg
    );
    let (width, height) = decoded.dimensions();
    assert!(
        width <= 128 && height <= 128,
        "thumbnail dimensions {width}x{height} exceed the 128px bound"
    );

    let coverless_lane = MediaLane::with_fixtures(&[1.0]);
    let coverless_output = coverless_lane.process(None).await;
    assert_eq!(
        read_audio_cover_thumbnail(&coverless_output).expect("read coverless artifact thumbnail"),
        None
    );
}

#[test]
fn id3_language_comments_round_trip_through_unrelated_set_and_clear_intent() {
    let tmp = TempDir::new().expect("fixture value");
    let path = tmp.path().join("comments.mp3");
    write_sine_mp3(&path, 0.1, 440.0);
    let audio = fs::read(&path).expect("fixture value");
    let offset = if audio.starts_with(b"ID3") {
        10 + audio[6..10]
            .iter()
            .fold(0usize, |size, byte| (size << 7) | usize::from(*byte))
    } else {
        0
    };
    let mut frames = Vec::new();
    for (language, descriptor, text) in [
        ("eng", "", "English comment"),
        ("fra", "comment", "French comment"),
        ("eng", "iTunNORM", "technical normalization"),
    ] {
        let mut payload = vec![0];
        payload.extend_from_slice(language.as_bytes());
        payload.extend_from_slice(descriptor.as_bytes());
        payload.push(0);
        payload.extend_from_slice(text.as_bytes());
        frames.extend_from_slice(b"COMM");
        frames.extend_from_slice(&(payload.len() as u32).to_be_bytes());
        frames.extend_from_slice(&[0, 0]);
        frames.extend_from_slice(&payload);
    }
    let size = frames.len();
    let mut tagged = b"ID3\x03\x00\x00".to_vec();
    for shift in [21, 14, 7, 0] {
        tagged.push(((size >> shift) & 0x7f) as u8);
    }
    tagged.extend(frames);
    tagged.extend_from_slice(&audio[offset..]);
    fs::write(&path, tagged).expect("fixture value");
    assert_eq!(
        read_metadata(&path)
            .expect("fixture value")
            .comment
            .as_deref(),
        Some("English comment")
    );
    save_metadata_intent(
        &path,
        &MetadataIntentPatch {
            genre: Some(PatchOp::Set("Audiobook".into())),
            ..Default::default()
        },
    )
    .expect("fixture value");
    {
        let input = crate::metadata::open_input(&path).expect("fixture value");
        let tags = input.tags();
        assert_eq!(
            tags.get("comment-eng").map(abb_ffmpeg::Text::display),
            Some("English comment".to_string())
        );
        assert_eq!(
            tags.get("comment-comment-fra")
                .map(abb_ffmpeg::Text::display),
            Some("French comment".to_string())
        );
    }
    save_metadata_intent(
        &path,
        &MetadataIntentPatch {
            comment: Some(PatchOp::Set("New comment".into())),
            ..Default::default()
        },
    )
    .expect("fixture value");
    assert_eq!(
        read_metadata(&path)
            .expect("fixture value")
            .comment
            .as_deref(),
        Some("New comment")
    );
    save_metadata_intent(
        &path,
        &MetadataIntentPatch {
            comment: Some(PatchOp::Clear),
            ..Default::default()
        },
    )
    .expect("fixture value");
    assert_eq!(read_metadata(&path).expect("fixture value").comment, None);
    let input = crate::metadata::open_input(&path).expect("fixture value");
    assert_eq!(
        input
            .tags()
            .get("comment-iTunNORM-eng")
            .map(abb_ffmpeg::Text::display),
        Some("technical normalization".to_string())
    );
}
