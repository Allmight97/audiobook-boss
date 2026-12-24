pub(crate) mod boxes;
#[cfg(test)]
pub(crate) mod chpl;
pub(crate) mod ilst;
pub(crate) mod metadata;
pub(crate) mod writer;

pub(crate) use metadata::{
    looks_like_mp4_family_file, read_bounded_cover_art, read_metadata, restore_source_tag,
    write_metadata,
};

pub(crate) use ilst::Mp4Tag;
#[cfg(test)]
pub(crate) use ilst::{AtomData, AtomIdent};
pub(crate) use writer::read_tag;
#[cfg(test)]
pub(crate) use writer::{write_chapters, write_tag};
