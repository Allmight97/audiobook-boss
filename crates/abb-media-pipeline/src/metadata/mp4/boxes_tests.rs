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
fn a_malformed_child_ends_the_readable_children_and_refuses_all_of_them() {
    let valid = encode_box(*b"data", &[0, 0, 0, 1, 0, 0, 0, 0, b'o', b'k']);
    let extended = |size: u64| [b"\0\0\0\x01free".as_slice(), &size.to_be_bytes()].concat();
    let cases: [(Vec<u8>, &str); 7] = [
        (b"\0\0\0\x0cab".to_vec(), "truncated child atom header"),
        (b"\0\0\0\0bad ".to_vec(), "unexpected zero-sized child atom"),
        (
            b"\0\0\0\x01free\0\0\0\0".to_vec(),
            "truncated 64-bit child atom header",
        ),
        (extended(15), "child atom extends past parent"),
        (extended(u64::MAX), "child atom extends past parent"),
        (b"\0\0\0\x07free".to_vec(), "child atom extends past parent"),
        (
            b"\0\0\0\x40\xa9cmtshort".to_vec(),
            "child atom extends past parent",
        ),
    ];
    for (malformed, problem) in cases {
        let content = [valid.clone(), malformed].concat();
        let readable = readable_children(&content);
        assert_eq!(readable.len(), 1, "{problem}");
        assert_eq!(readable[0].end, valid.len(), "{problem}");
        let refused = all_children(&content).expect_err(problem).to_string();
        assert!(refused.contains(problem), "{refused} lacks {problem}");
    }
}

#[test]
fn both_readers_agree_on_well_formed_children() {
    let mut wide = b"\0\0\0\x01free".to_vec();
    wide.extend_from_slice(&20u64.to_be_bytes());
    wide.extend_from_slice(b"abcd");
    let content = [encode_box(*b"data", b"ok"), wide, encode_box(*b"name", b"")].concat();
    let children = readable_children(&content);
    assert_eq!(children, all_children(&content).expect("well formed"));
    assert_eq!(children.len(), 3);
    assert_eq!(children[1].content(&content), b"abcd");
    assert_eq!(all_children(&[]).expect("empty"), Vec::new());
}

#[test]
fn strict_scan_reads_past_sixty_four_boxes_and_refuses_malformed_ends() {
    let scan = |parts: &[Vec<u8>]| {
        let mut file = tempfile::tempfile().expect("temp mp4");
        for part in parts {
            file.write_all(part).expect("write box");
        }
        let file_len = file.metadata().expect("stat").len();
        scan_top_level_strict(&mut file, file_len)
    };
    let ftyp = encode_box(*b"ftyp", b"M4A \0\0\0\0");

    let mut many = vec![ftyp.clone()];
    many.extend((0..70).map(|_| encode_box(*b"free", &[0u8; 4])));
    many.push(encode_box(*b"mdat", b"first-audio"));
    let boxes = scan(&many).expect("scan");
    assert_eq!(boxes.len(), 72);
    assert_eq!(boxes[71].fourcc, *b"mdat");

    let mut past_end = encode_box(*b"mdat", b"audio");
    past_end[3] = 200;
    for (parts, expected) in [
        (vec![ftyp, past_end], "past end of file"),
        (
            vec![encode_box(*b"mdat", b"audio"), vec![0u8; 3]],
            "trailing byte",
        ),
    ] {
        let error = scan(&parts).expect_err(expected).to_string();
        assert!(error.contains(expected), "{error}");
    }
}
