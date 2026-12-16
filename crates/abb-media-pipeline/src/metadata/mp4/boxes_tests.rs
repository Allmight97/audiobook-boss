use super::*;
use std::io::Write;
use tempfile::NamedTempFile;

#[test]
fn scans_zero_sized_last_box_and_extended_64_bit_box() {
    let ftyp = encode_box(*b"ftyp", b"isom\0\0\0\0");
    let mut big_box = Vec::new();
    big_box.extend_from_slice(&1u32.to_be_bytes());
    big_box.extend_from_slice(b"free");
    big_box.extend_from_slice(&20u64.to_be_bytes());
    big_box.extend_from_slice(b"abcd");

    let mut mdat_open = Vec::new();
    mdat_open.extend_from_slice(&0u32.to_be_bytes());
    mdat_open.extend_from_slice(b"mdat");
    mdat_open.extend_from_slice(b"audio-payload");

    let mut tmp = NamedTempFile::new().expect("temp mp4");
    tmp.write_all(&ftyp).expect("write ftyp");
    tmp.write_all(&big_box).expect("write extended free");
    tmp.write_all(&mdat_open).expect("write open-ended mdat");
    tmp.flush().expect("flush");

    let file_len = tmp.as_file().metadata().expect("stat").len();
    let mut file = std::fs::File::open(tmp.path()).expect("open");
    let boxes = scan_top_level(&mut file, file_len).expect("scan");

    assert_eq!(boxes.len(), 3);
    assert_eq!(boxes[1].fourcc, *b"free");
    assert_eq!(boxes[1].header_len, 16);
    assert_eq!(boxes[1].size, 20);
    assert!(!boxes[1].explicit_zero_size);
    assert_eq!(boxes[2].fourcc, *b"mdat");
    assert!(boxes[2].explicit_zero_size);
    assert_eq!(boxes[2].content_len(), b"audio-payload".len() as u64);
}

#[test]
fn distinguishes_iso_fullbox_meta_from_quicktime_meta() {
    let hdlr = default_meta_hdlr_box();
    let mut fullbox_meta = vec![0, 0, 0, 0];
    fullbox_meta.extend_from_slice(&hdlr);
    assert_eq!(meta_header_len(&fullbox_meta), 4);
    assert_eq!(meta_header_len(&hdlr), 0);
}

#[test]
fn strict_scan_rejects_truncated_box_and_trailing_bytes() {
    let ftyp = encode_box(*b"ftyp", b"isom\0\0\0\0");
    let mdat = encode_box(*b"mdat", b"0123456789abcdef");

    let mut truncated_bytes = [ftyp.clone(), mdat.clone()].concat();
    truncated_bytes.truncate(truncated_bytes.len() - 4);
    let mut truncated = NamedTempFile::new().expect("temp truncated");
    truncated.write_all(&truncated_bytes).expect("write");
    truncated.flush().expect("flush");
    let trunc_len = truncated.as_file().metadata().expect("stat").len();
    let mut trunc_file = std::fs::File::open(truncated.path()).expect("open");
    assert!(scan_top_level_strict(&mut trunc_file, trunc_len).is_err());

    let mut stray_bytes = [ftyp, mdat].concat();
    stray_bytes.extend_from_slice(&[1, 2, 3]);
    let mut stray = NamedTempFile::new().expect("temp stray");
    stray.write_all(&stray_bytes).expect("write");
    stray.flush().expect("flush");
    let stray_len = stray.as_file().metadata().expect("stat").len();
    let mut stray_file = std::fs::File::open(stray.path()).expect("open");
    assert!(scan_top_level_strict(&mut stray_file, stray_len).is_err());
}

#[test]
fn parse_child_slices_strict_rejects_zero_truncated_and_out_of_bounds_children() {
    let valid = encode_box(*b"data", &[0, 0, 0, 1, 0, 0, 0, 0, b'o', b'k']);

    let mut zero_sized = valid.clone();
    zero_sized.extend_from_slice(&[0, 0, 0, 0, b'b', b'a', b'd', b' ']);
    assert!(parse_child_slices_strict(&zero_sized).is_err());

    let mut truncated_hdr = valid.clone();
    truncated_hdr.extend_from_slice(&[0, 0, 0, 12, b'a', b'b']);
    assert!(parse_child_slices_strict(&truncated_hdr).is_err());

    let mut oversized = valid;
    oversized.extend_from_slice(&64u32.to_be_bytes());
    oversized.extend_from_slice(b"\xa9cmt");
    oversized.extend_from_slice(b"short");
    assert!(parse_child_slices_strict(&oversized).is_err());
}

fn sha256_hex(bytes: &[u8]) -> String {
    Sha256::digest(bytes)
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect()
}

fn mp4_file(parts: &[Vec<u8>]) -> NamedTempFile {
    let mut tmp = NamedTempFile::new().expect("temp mp4");
    for part in parts {
        tmp.write_all(part).expect("write box");
    }
    tmp.flush().expect("flush");
    tmp
}

#[test]
fn media_data_digest_hashes_every_mdat_in_order_past_sixty_four_boxes() {
    let mut parts = vec![encode_box(*b"ftyp", b"M4A \0\0\0\0")];
    parts.extend((0..70).map(|_| encode_box(*b"free", &[0u8; 4])));
    parts.push(encode_box(*b"mdat", b"first-audio"));
    parts.push(encode_box(*b"moov", &[1u8; 16]));
    let mut open_ended = 0u32.to_be_bytes().to_vec();
    open_ended.extend_from_slice(b"mdat");
    open_ended.extend_from_slice(b"second-audio");
    parts.push(open_ended);
    let tmp = mp4_file(&parts);

    let digest = digest_media_data(tmp.path()).expect("digest");

    assert_eq!(
        digest.mdat_sha256,
        [sha256_hex(b"first-audio"), sha256_hex(b"second-audio")]
    );
    assert_eq!(digest.boxes.len(), 74);
    assert_eq!(digest.boxes[72].fourcc, "moov");
    assert_eq!(digest.boxes[71].size, 8 + b"first-audio".len() as u64);
}

#[test]
fn media_data_digest_changes_when_audio_bytes_change() {
    let before = mp4_file(&[
        encode_box(*b"ftyp", b"M4A \0\0\0\0"),
        encode_box(*b"mdat", b"audio-one"),
    ]);
    let after = mp4_file(&[
        encode_box(*b"ftyp", b"M4A \0\0\0\0"),
        encode_box(*b"moov", &[2u8; 8]),
        encode_box(*b"mdat", b"audio-two"),
    ]);
    assert_ne!(
        digest_media_data(before.path())
            .expect("digest")
            .mdat_sha256,
        digest_media_data(after.path()).expect("digest").mdat_sha256
    );
}

#[test]
fn media_data_digest_refuses_missing_empty_or_malformed_mdat() {
    let missing = mp4_file(&[
        encode_box(*b"ftyp", b"M4A \0\0\0\0"),
        encode_box(*b"moov", &[1u8; 8]),
    ]);
    let empty = mp4_file(&[
        encode_box(*b"ftyp", b"M4A \0\0\0\0"),
        encode_box(*b"mdat", b""),
    ]);
    let mut truncated = encode_box(*b"mdat", b"audio");
    truncated[3] = 200;
    let past_end = mp4_file(&[encode_box(*b"ftyp", b"M4A \0\0\0\0"), truncated]);
    let trailing = mp4_file(&[encode_box(*b"mdat", b"audio"), vec![0u8; 3]]);

    for (name, file, expected) in [
        ("missing", &missing, "no mdat"),
        ("empty", &empty, "no payload"),
        ("past end", &past_end, "past end of file"),
        ("trailing", &trailing, "trailing byte"),
    ] {
        let error = digest_media_data(file.path()).expect_err(name).to_string();
        assert!(error.contains(expected), "{name}: {error}");
    }
}
