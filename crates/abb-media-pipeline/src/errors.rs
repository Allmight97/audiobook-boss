use std::{fmt, path::Path};
use thiserror::Error;

#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize, specta::Type)]
#[serde(rename_all = "snake_case")]
pub enum AppErrorCategory {
    Validation,
    Conflict,
    Cancellation,
    Toolchain,
    Processing,
    Resource,
    Io,
    Internal,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize, specta::Type)]
#[serde(rename_all = "snake_case")]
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

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize, specta::Type)]
#[serde(rename_all = "camelCase")]
pub struct AppErrorEnvelope {
    pub code: AppErrorCode,
    pub category: AppErrorCategory,
    pub message: String,
    pub detail: Option<String>,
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

impl AppErrorCategory {
    pub(crate) fn log_label(self) -> &'static str {
        match self {
            Self::Validation => "validation",
            Self::Conflict => "conflict",
            Self::Cancellation => "cancellation",
            Self::Toolchain => "toolchain",
            Self::Processing => "processing",
            Self::Resource => "resource",
            Self::Io => "io",
            Self::Internal => "internal",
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
        match error {
            MediaError::FileValidation(message) => Self::new(
                AppErrorCode::FileValidationFailed,
                AppErrorCategory::Validation,
                format!("File validation failed: {message}"),
                None,
            ),
            MediaError::InvalidInput(message) => Self::new(
                AppErrorCode::InvalidInput,
                AppErrorCategory::Validation,
                format!("Invalid input: {message}"),
                None,
            ),
            MediaError::Io(error) => Self::new(
                AppErrorCode::IoError,
                AppErrorCategory::Io,
                format!("IO operation failed: {}", error),
                Some(error.to_string()),
            ),
            MediaError::Ffmpeg(error) => Self::new(
                AppErrorCode::FfmpegError,
                AppErrorCategory::Toolchain,
                format!("FFmpeg error: {}", error),
                Some(error.to_string()),
            ),
            MediaError::TempDirectoryCreation(message) => Self::new(
                AppErrorCode::TempDirectoryCreationFailed,
                AppErrorCategory::Resource,
                format!("Temporary directory creation failed: {message}"),
                None,
            ),
            MediaError::ResourceCleanup(message) => Self::new(
                AppErrorCode::ResourceCleanupFailed,
                AppErrorCategory::Resource,
                format!("Resource cleanup failed: {message}"),
                None,
            ),
            MediaError::General(message) => Self::new(
                AppErrorCode::InternalError,
                AppErrorCategory::Internal,
                format!("Operation failed: {message}"),
                None,
            ),
            MediaError::ImageProcessing(message) => Self::new(
                AppErrorCode::ImageProcessingError,
                AppErrorCategory::Processing,
                format!("Image processing error: {message}"),
                None,
            ),
            MediaError::Cancellation(message) => Self::new(
                AppErrorCode::ProcessingCancelled,
                AppErrorCategory::Cancellation,
                message.clone(),
                None,
            ),
        }
    }
}

impl AppErrorEnvelope {
    pub fn new(
        code: AppErrorCode,
        category: AppErrorCategory,
        message: impl Into<String>,
        detail: Option<String>,
    ) -> Self {
        Self {
            code,
            category,
            message: message.into(),
            detail,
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

impl specta::Type for MediaError {
    fn definition(types: &mut specta::Types) -> specta::datatype::DataType {
        <String as specta::Type>::definition(types)
    }
}

#[cfg(test)]
#[path = "errors_tests.rs"]
mod tests;
