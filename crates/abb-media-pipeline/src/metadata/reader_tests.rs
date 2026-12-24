use super::read_comment;
use super::{first_tag_with_lookup, parse_position_field};
use crate::metadata::field_schema::position_keys;
use abb_ffmpeg::{Step, Tags};
use abb_metadata_core::PositionField;
use std::collections::BTreeMap;

fn add(tags: &mut Tags, key: &str, value: &str) {
    tags.push(key, value, Step::SetTags).expect("tag");
}

#[test]
fn comment_read_prefers_undescribed_text_and_ignores_itunes_technical_records() {
    let mut dict = Tags::default();
    add(&mut dict, "comment-iTunSMPB-eng", "gapless");
    assert_eq!(read_comment(&dict), None);
    add(&mut dict, "comment-reader note", "Note");
    assert_eq!(read_comment(&dict).as_deref(), Some("Note"));
    add(&mut dict, "comment-fra", "French");
    add(&mut dict, "comment-eng", "English");
    assert_eq!(read_comment(&dict).as_deref(), Some("English"));
    add(&mut dict, "comment", "Canonical");
    assert_eq!(read_comment(&dict).as_deref(), Some("Canonical"));
}

#[test]
fn every_known_tag_alias_reads_into_its_field() {
    let rows: [(PositionField, &[&str], &[&str]); 2] = [
        (
            PositionField::Track,
            &["track", "tracknumber", "trkn"],
            &["tracktotal", "totaltracks", "totaltrack"],
        ),
        (
            PositionField::Disk,
            &["disc", "disk", "discnumber", "disknumber"],
            &["disctotal", "disktotal", "totaldiscs", "totaldisks"],
        ),
    ];
    for (field, number_keys, total_keys) in rows {
        let keys = position_keys(field);
        for key in number_keys {
            let tags = BTreeMap::from([(*key, "7".to_string())]);
            let selected = first_tag_with_lookup(keys.read_number, |name| tags.get(name).cloned());
            assert_eq!(selected.as_deref(), Some("7"), "{field:?} number key {key}");
        }
        for key in total_keys {
            let tags = BTreeMap::from([(*key, "42".to_string())]);
            let selected = first_tag_with_lookup(keys.read_total, |name| tags.get(name).cloned());
            assert_eq!(selected.as_deref(), Some("42"), "{field:?} total key {key}");
        }
    }
}

#[test]
fn a_position_takes_its_total_inline_or_from_its_own_tag_and_needs_a_number() {
    for (number, total, expected) in [
        ("3/12", None, Some((3, Some(12)))),
        ("3", Some("12"), Some((3, Some(12)))),
        ("abc", Some("12"), None),
        ("", Some("12"), None),
    ] {
        assert_eq!(parse_position_field(Some(number), total), expected);
    }
}
