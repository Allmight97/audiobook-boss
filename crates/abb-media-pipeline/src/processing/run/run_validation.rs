use crate::audio;
use crate::errors::{MediaError, Result};
use crate::processing::ProcessPayload;
use std::collections::HashSet;
use std::path::Path;

use crate::audio::FileListInfo;

pub(super) fn inspect_and_validate_external_processing_contract(
    payload: &ProcessPayload,
) -> Result<FileListInfo> {
    if payload.titles.iter().any(|title| {
        !title
            .sources
            .iter()
            .any(|source| source.path == title.anchor)
    }) {
        return Err(MediaError::InvalidInput(
            "Every title needs its metadata source among its ordered audio sources.".into(),
        ));
    }
    let sources = || payload.titles.iter().flat_map(|title| &title.sources);
    let input_paths = sources()
        .map(|source| audio::validate_input_audio_path(Path::new(&source.path)))
        .collect::<Result<Vec<_>>>()?;
    if input_paths.iter().collect::<HashSet<_>>().len() != input_paths.len() {
        return Err(MediaError::InvalidInput(
            "An audio source can belong to only one output title.".into(),
        ));
    }
    let imported: Vec<_> = input_paths
        .into_iter()
        .zip(sources().map(|source| source.imported.as_deref()))
        .collect();
    let files = audio::files_for_export(&imported, payload.accepted_aac_decoder()?)?;
    Ok(FileListInfo::from_files(files))
}
