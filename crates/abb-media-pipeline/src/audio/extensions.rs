use std::path::Path;

use crate::errors::{MediaError, Result};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SupportedAudioFormat {
    pub extension: &'static str,
    pub label: &'static str,
}

pub const SUPPORTED_AUDIO_FORMATS: &[SupportedAudioFormat] = &[
    SupportedAudioFormat {
        extension: "mka",
        label: "MKA",
    },
    SupportedAudioFormat {
        extension: "mp3",
        label: "MP3",
    },
    SupportedAudioFormat {
        extension: "m4a",
        label: "M4A/M4B",
    },
    SupportedAudioFormat {
        extension: "m4b",
        label: "M4A/M4B",
    },
    SupportedAudioFormat {
        extension: "aac",
        label: "AAC",
    },
    SupportedAudioFormat {
        extension: "wav",
        label: "WAV",
    },
    SupportedAudioFormat {
        extension: "flac",
        label: "FLAC",
    },
];

pub fn audio_format_for_path(path: &Path) -> Result<&'static SupportedAudioFormat> {
    let ext = path
        .extension()
        .and_then(|s| s.to_str())
        .map(|s| s.to_ascii_lowercase())
        .ok_or_else(|| MediaError::InvalidInput("File has no extension".to_string()))?;

    SUPPORTED_AUDIO_FORMATS
        .iter()
        .find(|format| format.extension == ext)
        .ok_or_else(|| MediaError::InvalidInput(format!("Unsupported audio format: {ext}")))
}

#[cfg(test)]
#[path = "extensions_tests.rs"]
mod tests;
