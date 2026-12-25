use super::*;

#[test]
fn a_utf16_atom_round_trips_and_keeps_its_type() {
    let mut tag = Mp4Tag::default();
    tag.set_data(
        AtomIdent::Fourcc(ALBUM_ATOM),
        AtomData::Utf16("UTF16 \u{2014} Album".to_string()),
    );

    let encoded = tag.encode_ilst();
    let ilst_slices = parse_child_slices(&encoded).expect("parse wrapper");
    let decoded = Mp4Tag::parse_ilst(ilst_slices[0].content(&encoded)).expect("parse ilst");

    assert_eq!(
        decoded.first_fourcc_string(ALBUM_ATOM),
        Some("UTF16 \u{2014} Album")
    );
    assert!(encoded
        .windows(8)
        .any(|bytes| bytes == b"data\x00\x00\x00\x02"));
}

#[test]
fn round_trip_preserves_nameless_freeform_nonzero_version_data_and_non_data_children() {
    let nameless_freeform = encode_box(
        *b"----",
        &[
            encode_full_box(*b"mean", 0, [0; 3], b"com.vendor"),
            encode_box(*b"data", &[0, 0, 0, 1, 0, 0, 0, 0, b'v', b'a', b'l']),
        ]
        .concat(),
    );
    let versioned_data = encode_box(*b"data", &[1, 0, 0, 1, 0, 0, 0, 0, b'v', b'1']);
    let extra_child = encode_box(*b"meta", b"custom-sibling");
    let mixed_item = encode_box(*b"cust", &[versioned_data, extra_child].concat());
    let title_item = encode_box(
        TITLE_ATOM,
        &encode_box(*b"data", &[0, 0, 0, 1, 0, 0, 0, 0, b'A']),
    );
    let ilst_body = [title_item, nameless_freeform.clone(), mixed_item.clone()].concat();

    let mut tag = Mp4Tag::parse_ilst_strict(&ilst_body).expect("strict parse");
    tag.set_fourcc_utf8(TITLE_ATOM, "Edited");
    let rebuilt = tag.encode_ilst();
    let ilst_slices = parse_child_slices_strict(&rebuilt).expect("wrapper");
    let children = parse_child_slices_strict(ilst_slices[0].content(&rebuilt)).expect("children");
    assert_eq!(children.len(), 3);
    let rebuilt_body = ilst_slices[0].content(&rebuilt);
    assert_eq!(
        &rebuilt_body[children[1].start..children[1].end],
        nameless_freeform.as_slice()
    );
    assert_eq!(
        &rebuilt_body[children[2].start..children[2].end],
        mixed_item.as_slice()
    );
}
