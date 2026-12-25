use super::container::Container;
use super::cover_choice::CoverChoice;
use super::field_schema::{comment_key_rank, position_keys, text_keys, KeySet, ALBUM_SORT_KEYS};
use super::{mp4, normalize_publication_date, split_series_list, AudiobookMetadata};
use crate::errors::{sanitize_path_for_display, MediaError, Result};
use abb_ffmpeg::{Input, StreamFacts, Tags, Text};
use abb_metadata_core::{PositionField, TextField};
use std::path::Path;

pub fn read_metadata<P: AsRef<Path>>(file_path: P) -> Result<AudiobookMetadata> {
    let path = file_path.as_ref();

    if !path.exists() {
        return Err(MediaError::FileValidation(format!(
            "File not found: {}",
            sanitize_path_for_display(path)
        )));
    }

    super::journal::recover_if_present(path)?;

    if mp4::looks_like_mp4_family_file(path)? {
        let mut metadata = mp4::read_metadata(path)?;
        metadata.cover_art = normalize_cover_art(metadata.cover_art);
        return Ok(metadata);
    }

    metadata_of_input(&crate::metadata::open_input(path)?, path)
}

pub(crate) fn metadata_of_input(input: &Input, path: &Path) -> Result<AudiobookMetadata> {
    if Container::of_input(input).is_mp4_family() {
        let mut metadata = mp4::read_metadata(path)?;
        metadata.cover_art = normalize_cover_art(metadata.cover_art);
        return Ok(metadata);
    }
    read_metadata_with_ffmpeg_input(input)
}

pub(crate) fn has_attached_picture(input: &Input) -> bool {
    input
        .streams()
        .iter()
        .any(|stream| input.attached_picture(stream.index).is_some())
}

fn read_metadata_with_ffmpeg_input(ictx: &Input) -> Result<AudiobookMetadata> {
    let dict = ictx.tags();

    let mut metadata = AudiobookMetadata::new();

    for field in TextField::ALL {
        let value = read_text(&dict, field);
        match field {
            TextField::Date => {
                metadata.date = value.as_deref().and_then(normalize_publication_date);
            }
            TextField::Series => {
                (metadata.series, metadata.subseries) = split_series_list(value.as_deref());
            }
            TextField::SeriesPart => {
                (metadata.series_part, metadata.subseries_part) =
                    split_series_list(value.as_deref());
            }
            TextField::Title
            | TextField::Artist
            | TextField::Album
            | TextField::Composer
            | TextField::Genre
            | TextField::Comment
            | TextField::Description => *metadata.text_mut(field) = value,
        }
    }
    metadata.album_sort = first_tag_keys(&dict, &ALBUM_SORT_KEYS);
    for field in PositionField::ALL {
        let keys = position_keys(field);
        *metadata.position_mut(field) = parse_position_field(
            first_tag_keys(&dict, keys.read_number).as_deref(),
            first_tag_keys(&dict, keys.read_total).as_deref(),
        );
    }

    metadata.cover_art = extract_attached_pic(ictx);

    Ok(metadata)
}

fn read_text(dict: &Tags, field: TextField) -> Option<String> {
    match text_keys(field).read {
        KeySet::Keys(keys) => first_tag_keys(dict, keys),
        KeySet::UserComments => read_comment(dict),
    }
}

fn read_comment(dict: &Tags) -> Option<String> {
    dict.iter()
        .filter_map(|(key, value)| {
            let key = key.display();
            comment_key_rank(&key).map(|rank| (rank, key.to_ascii_lowercase(), value))
        })
        .min_by(|left, right| (left.0, &left.1).cmp(&(right.0, &right.1)))
        .map(|(_, _, value)| value.display())
}

fn normalize_cover_art(cover_art: Option<Vec<u8>>) -> Option<Vec<u8>> {
    cover_art.filter(|bytes| !bytes.is_empty())
}

fn first_tag_with_lookup<F>(keys: &[&str], mut lookup: F) -> Option<String>
where
    F: FnMut(&str) -> Option<String>,
{
    keys.iter().find_map(|key| lookup(key))
}

pub(crate) fn display_tags(dict: &Tags) -> (Option<String>, Option<String>) {
    (
        read_text(dict, TextField::Title),
        read_text(dict, TextField::Artist),
    )
}

fn first_tag_keys(dict: &Tags, keys: &[&str]) -> Option<String> {
    first_tag_with_lookup(keys, |key| dict.get(key).map(Text::display))
}

fn parse_position_field(primary: Option<&str>, total: Option<&str>) -> Option<(u32, Option<u32>)> {
    let primary = primary?.trim();
    if primary.is_empty() {
        return None;
    }

    if let Some((number, total)) = parse_number_pair(primary) {
        return Some((number, total));
    }

    let number = primary.parse::<u32>().ok()?;
    let total = total.and_then(parse_total_value);
    Some((number, total))
}

fn parse_number_pair(value: &str) -> Option<(u32, Option<u32>)> {
    let (number, total) = value.split_once('/')?;
    let number = number.trim().parse::<u32>().ok()?;
    let total = parse_total_value(total);
    Some((number, total))
}

fn parse_total_value(value: &str) -> Option<u32> {
    value.trim().parse::<u32>().ok()
}

pub(super) fn extract_attached_pic(ictx: &Input) -> Option<Vec<u8>> {
    let mut choice = CoverChoice::default();
    for stream in ictx.streams() {
        let Some(bytes) = ictx.attached_picture(stream.index) else {
            continue;
        };
        if let Some(front) = choice.offer(is_front_cover(&stream), bytes) {
            return Some(front);
        }
    }
    choice.fallback()
}

fn tag(tags: &Tags, key: &str) -> String {
    tags.get(key).map(Text::display).unwrap_or_default()
}

fn is_front_cover(stream: &StreamFacts) -> bool {
    let tags = &stream.tags;
    tag(tags, "comment") == super::cover_art::embedding::FRONT_COVER_COMMENT
        || super::matroska_cover::is_cover(&tag(tags, "filename"), &tag(tags, "mimetype"))
}

#[cfg(test)]
#[path = "reader_tests.rs"]
mod tests;
