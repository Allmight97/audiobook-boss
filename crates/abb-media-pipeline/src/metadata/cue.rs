use super::{parse_cue, validate_chapters, ChapterSpec, CueInterpretation};
use crate::errors::{MediaError, Result};
use abb_metadata_core::normalize_embedded_chapters;
use std::collections::HashMap;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, PoisonError};

#[derive(Debug, Clone, PartialEq)]
pub struct ChapterPlan {
    pub chapters: Vec<ChapterSpec>,
    pub from_cue: bool,
    pub source_fingerprint: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CueStatus {
    Ready,
    NeedsConfirmation,
    Invalid,
    Ignored,
    EmbeddedPreferred,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CueChoice {
    ConfirmHundredths,
    Ignore,
}

impl CueStatus {
    pub(crate) fn actions(self) -> Vec<CueChoice> {
        match self {
            Self::NeedsConfirmation => vec![CueChoice::ConfirmHundredths, CueChoice::Ignore],
            Self::Ready | Self::Invalid => vec![CueChoice::Ignore],
            Self::Ignored | Self::EmbeddedPreferred => Vec::new(),
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct CueSource {
    pub file_name: String,
    pub status: CueStatus,
    pub message: String,
    pub actions: Vec<CueChoice>,
}

impl CueSource {
    pub fn new(file_name: String, status: CueStatus, message: String) -> Self {
        Self {
            file_name,
            status,
            message,
            actions: status.actions(),
        }
    }

    pub fn set_status(&mut self, status: CueStatus) {
        self.status = status;
        self.actions = status.actions();
    }
}

pub fn source_fingerprint_from_metadata(stat: &std::fs::Metadata) -> Result<String> {
    let modified = stat
        .modified()?
        .duration_since(std::time::UNIX_EPOCH)
        .map_err(|_| MediaError::InvalidInput("Audio modification time is invalid".into()))?;
    Ok(format!("{}:{}", stat.len(), modified.as_nanos()))
}

pub fn source_fingerprint(path: &Path) -> Result<String> {
    let stat = std::fs::metadata(path)?;
    source_fingerprint_from_metadata(&stat)
}

pub fn validate_source_fingerprint(stat: &std::fs::Metadata, expected: &str) -> Result<()> {
    if source_fingerprint_from_metadata(stat)? != expected {
        return Err(MediaError::InvalidInput(
            "Audio changed since inspection. Remove and import it again.".into(),
        ));
    }
    Ok(())
}

#[derive(Default)]
pub(crate) struct CueListings(Mutex<HashMap<PathBuf, Arc<[PathBuf]>>>);

impl CueListings {
    fn in_folder(&self, folder: &Path) -> Result<Arc<[PathBuf]>> {
        let mut listings = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        if let Some(cues) = listings.get(folder) {
            return Ok(Arc::clone(cues));
        }
        let mut cues = Vec::new();
        for entry in std::fs::read_dir(folder)? {
            let candidate = entry?.path();
            if candidate
                .extension()
                .is_some_and(|extension| extension.eq_ignore_ascii_case("cue"))
            {
                cues.push(candidate);
            }
        }
        let cues: Arc<[PathBuf]> = cues.into();
        listings.insert(folder.to_path_buf(), Arc::clone(&cues));
        Ok(cues)
    }
}

pub(crate) struct ChapterReading {
    pub(crate) duration_ms: i64,
    pub(crate) length_estimated: bool,
    pub(crate) source_fingerprint: String,
}

pub(crate) fn inspect_chapter_source(
    path: &Path,
    reading: ChapterReading,
    embedded: &mut Vec<ChapterSpec>,
    listings: &CueListings,
) -> Result<(ChapterPlan, Option<CueSource>)> {
    let ChapterReading {
        duration_ms,
        length_estimated,
        source_fingerprint,
    } = reading;
    *embedded = normalize_embedded_chapters(embedded, (!length_estimated).then_some(duration_ms))?;
    let mut plan = ChapterPlan {
        chapters: embedded.clone(),
        from_cue: false,
        source_fingerprint,
    };
    if !path
        .extension()
        .is_some_and(|e| e.eq_ignore_ascii_case("mp3"))
    {
        return Ok((plan, None));
    }
    let parent = path
        .parent()
        .ok_or_else(|| MediaError::InvalidInput("Audio has no parent directory".into()))?;
    let cues = listings.in_folder(parent)?;
    let matches: Vec<&PathBuf> = cues
        .iter()
        .filter(|cue| cue.file_stem() == path.file_stem())
        .collect();
    if matches.is_empty() {
        return Ok((plan, None));
    }
    let file_name = matches[0]
        .file_name()
        .unwrap_or_default()
        .to_string_lossy()
        .into_owned();
    let mut status = CueStatus::Invalid;
    let mut message = String::new();
    if !embedded.is_empty() {
        status = CueStatus::EmbeddedPreferred;
        message = "Using embedded chapters; sibling CUE was not applied.".into();
    } else if matches.len() != 1 {
        message =
            "Multiple same-stem CUE files found. Keep one sidecar or explicitly ignore CUE.".into();
    } else {
        match read_cue(matches[0], parent, duration_ms) {
            Ok(sheet) => {
                status = match sheet.interpretation {
                    CueInterpretation::Frames75 => CueStatus::Ready,
                    CueInterpretation::Hundredths => CueStatus::NeedsConfirmation,
                };
                if path.file_name() != Some(std::ffi::OsStr::new(&sheet.file_name)) {
                    message = format!(
                        "CUE FILE names ‘{}’; using the selected same-stem MP3.",
                        sheet.file_name
                    );
                }
                plan.chapters = sheet.chapters;
                plan.from_cue = true;
            }
            Err(error) => message = error.to_string(),
        }
    }
    let cue = CueSource::new(file_name, status, message);
    Ok((plan, Some(cue)))
}

fn read_cue(path: &Path, parent: &Path, duration_ms: i64) -> Result<super::CueSheet> {
    if path.canonicalize()?.parent() != Some(parent) {
        return Err(MediaError::InvalidInput(
            "CUE sidecar must remain in the audio directory".into(),
        ));
    }
    if !std::fs::metadata(path)?.is_file() {
        return Err(MediaError::InvalidInput(
            "CUE sidecar is not a regular file".into(),
        ));
    }
    let file = std::fs::File::open(path)?;
    if !file.metadata()?.is_file() {
        return Err(MediaError::InvalidInput(
            "CUE sidecar is not a regular file".into(),
        ));
    }
    let mut text = String::new();
    file.take(1_048_577).read_to_string(&mut text).map_err(|error| {
        if error.kind() == std::io::ErrorKind::InvalidData {
            MediaError::InvalidInput("CUE text must be UTF-8. Save the sidecar as UTF-8 and import the MP3 again, or ignore CUE.".into())
        } else {
            error.into()
        }
    })?;
    if text.len() > 1_048_576 {
        return Err(MediaError::InvalidInput(
            "CUE exceeds the 1 MiB text limit".into(),
        ));
    }
    Ok(parse_cue(&text, duration_ms)?)
}

pub fn validate_chapter_plan(path: &Path, duration_ms: i64, plan: &ChapterPlan) -> Result<()> {
    if source_fingerprint(path)? != plan.source_fingerprint {
        return Err(MediaError::InvalidInput(
            "Audio changed since chapter inspection. Remove and import it again.".into(),
        ));
    }
    validate_chapters(&plan.chapters, duration_ms)?;
    Ok(())
}

#[cfg(test)]
#[path = "cue_tests.rs"]
mod tests;
