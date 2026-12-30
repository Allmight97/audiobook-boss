use std::{fmt, path::Path};
use thiserror::Error;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AppErrorCode {
    FileValidationFailed,
    InvalidInput,
    StaleIntent,
    IoError,
    FfmpegError,
    TempDirectoryCreationFailed,
    ResourceCleanupFailed,
    SecureStorageFailed,
    InternalError,
    ImageProcessingError,
    ProcessingCancelled,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AppErrorEnvelope {
    pub code: AppErrorCode,
    pub message: String,
}

#[derive(Error, Debug)]
pub enum MediaError {
    #[error("File validation failed: {0}")]
    FileValidation(String),

    #[error("Invalid input: {0}")]
    InvalidInput(String),

    #[error("IO operation failed: {0}")]
    Io(#[from] std::io::Error),

    #[error("FFmpeg error: {0}")]
    Ffmpeg(#[from] abb_ffmpeg::Error),

    #[error("Temporary directory creation failed: {0}")]
    TempDirectoryCreation(String),

    #[error("Resource cleanup failed: {0}")]
    ResourceCleanup(String),

    #[error("Operation failed: {0}")]
    General(String),

    #[error("Image processing error: {0}")]
    ImageProcessing(String),

    #[error("{0}")]
    Cancellation(String),
}

pub type Result<T> = std::result::Result<T, MediaError>;

impl MediaError {
    pub fn cancelled() -> Self {
        Self::Cancellation("Processing was cancelled".to_string())
    }
}

impl AppErrorCode {
    pub(crate) fn log_label(self) -> &'static str {
        match self {
            Self::FileValidationFailed => "file_validation_failed",
            Self::InvalidInput => "invalid_input",
            Self::StaleIntent => "stale_intent",
            Self::IoError => "io_error",
            Self::FfmpegError => "ffmpeg_error",
            Self::TempDirectoryCreationFailed => "temp_directory_creation_failed",
            Self::ResourceCleanupFailed => "resource_cleanup_failed",
            Self::SecureStorageFailed => "secure_storage_failed",
            Self::InternalError => "internal_error",
            Self::ImageProcessingError => "image_processing_error",
            Self::ProcessingCancelled => "processing_cancelled",
        }
    }
}

impl From<MediaError> for AppErrorEnvelope {
    fn from(error: MediaError) -> Self {
        Self::from(&error)
    }
}

impl From<&MediaError> for AppErrorEnvelope {
    fn from(error: &MediaError) -> Self {
        let code = match error {
            MediaError::FileValidation(_) => AppErrorCode::FileValidationFailed,
            MediaError::InvalidInput(_) => AppErrorCode::InvalidInput,
            MediaError::Io(_) => AppErrorCode::IoError,
            MediaError::Ffmpeg(_) => AppErrorCode::FfmpegError,
            MediaError::TempDirectoryCreation(_) => AppErrorCode::TempDirectoryCreationFailed,
            MediaError::ResourceCleanup(_) => AppErrorCode::ResourceCleanupFailed,
            MediaError::General(_) => AppErrorCode::InternalError,
            MediaError::ImageProcessing(_) => AppErrorCode::ImageProcessingError,
            MediaError::Cancellation(_) => AppErrorCode::ProcessingCancelled,
        };
        Self {
            code,
            message: error.to_string(),
        }
    }
}

impl fmt::Display for AppErrorEnvelope {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}", self.message)
    }
}

pub fn sanitize_path_for_display(path: &Path) -> String {
    path.file_name()
        .or_else(|| {
            path.components()
                .next_back()
                .map(|component| component.as_os_str())
        })
        .map(|name| name.to_string_lossy().into_owned())
        .filter(|name| !name.is_empty())
        .unwrap_or_else(|| "[path]".to_string())
}

pub fn sanitize_path_str_for_display(path: &str) -> String {
    sanitize_path_for_display(Path::new(path))
}

#[cfg(test)]
#[path = "errors_tests.rs"]
mod tests;
