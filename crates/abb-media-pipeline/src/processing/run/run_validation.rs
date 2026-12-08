use crate::audio;
use crate::errors::{MediaError, Result};
use crate::processing::ProcessPayload;
use std::collections::{HashMap, HashSet};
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
    let chapter_plans: HashMap<String, crate::metadata::ChapterPlan> = input_paths
        .iter()
        .zip(sources())
        .filter_map(|(canonical, source)| {
            Some((canonical.to_str()?.to_owned(), source.chapter_plan.clone()?))
        })
        .collect();
    let mut file_info = audio::get_file_list_info(&input_paths, payload.accepted_aac_decoder()?)?;
    audio::apply_chapter_plans(&mut file_info, Some(&chapter_plans))?;
    Ok(file_info)
}
