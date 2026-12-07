use std::{fmt, path::PathBuf};

use abb_media_pipeline::errors::{AppErrorCategory, AppErrorCode, AppErrorEnvelope, MediaError};

#[derive(Debug)]
pub enum AppError {
    Media(MediaError),
    FileValidation(String),
    InvalidInput(String),
    StaleIntent(String),
    Io(std::io::Error),
    Ffmpeg(abb_ffmpeg::Error),
    SecureStorage(String),
    General(String),
    Cancellation(String),
    Closing,
    AlreadyRunning(PathBuf),
}

pub type Result<T> = std::result::Result<T, AppError>;

impl AppError {
    pub fn cancelled() -> Self {
        Self::Cancellation("Processing was cancelled".to_string())
    }
}

impl fmt::Display for AppError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Media(error) => write!(f, "{error}"),
            Self::FileValidation(message) => write!(f, "File validation failed: {message}"),
            Self::InvalidInput(message) => write!(f, "Invalid input: {message}"),
            Self::StaleIntent(message) => write!(f, "{message}"),
            Self::Io(error) => write!(f, "IO operation failed: {error}"),
            Self::Ffmpeg(error) => write!(f, "FFmpeg error: {error}"),
            Self::SecureStorage(message) => write!(f, "Secure storage failed: {message}"),
            Self::General(message) => write!(f, "Operation failed: {message}"),
            Self::Cancellation(message) => write!(f, "{message}"),
            Self::Closing => write!(f, "Operation failed: ABB is closing."),
            Self::AlreadyRunning(path) => {
                write!(
                    f,
                    "ABB is already running: another copy is using {}",
                    path.display()
                )
            }
        }
    }
}

impl std::error::Error for AppError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::Media(error) => Some(error),
            Self::Io(error) => Some(error),
            Self::Ffmpeg(error) => Some(error),
            _ => None,
        }
    }
}

impl From<MediaError> for AppError {
    fn from(error: MediaError) -> Self {
        match error {
            MediaError::FileValidation(message) => Self::FileValidation(message),
            MediaError::InvalidInput(message) => Self::InvalidInput(message),
            MediaError::Io(error) => Self::Io(error),
            MediaError::Ffmpeg(error) => Self::Ffmpeg(error),
            MediaError::Cancellation(message) => Self::Cancellation(message),
            other => Self::Media(other),
        }
    }
}

impl From<std::io::Error> for AppError {
    fn from(error: std::io::Error) -> Self {
        Self::Io(error)
    }
}

impl From<abb_ffmpeg::Error> for AppError {
    fn from(error: abb_ffmpeg::Error) -> Self {
        Self::Ffmpeg(error)
    }
}

impl From<abb_output_artifact_core::OutputArtifactCoreError> for AppError {
    fn from(error: abb_output_artifact_core::OutputArtifactCoreError) -> Self {
        Self::from(MediaError::from(error))
    }
}

impl From<abb_metadata_core::MetadataCoreError> for AppError {
    fn from(error: abb_metadata_core::MetadataCoreError) -> Self {
        Self::from(MediaError::from(error))
    }
}

impl From<AppError> for AppErrorEnvelope {
    fn from(error: AppError) -> Self {
        Self::from(&error)
    }
}

impl From<&AppError> for AppErrorEnvelope {
    fn from(error: &AppError) -> Self {
        match error {
            AppError::Media(media) => Self::from(media),
            AppError::FileValidation(message) => Self::new(
                AppErrorCode::FileValidationFailed,
                AppErrorCategory::Validation,
                format!("File validation failed: {message}"),
                None,
            ),
            AppError::InvalidInput(message) => Self::new(
                AppErrorCode::InvalidInput,
                AppErrorCategory::Validation,
                format!("Invalid input: {message}"),
                None,
            ),
            AppError::StaleIntent(message) => Self::new(
                AppErrorCode::StaleIntent,
                AppErrorCategory::Conflict,
                message.clone(),
                None,
            ),
            AppError::Io(error) => Self::new(
                AppErrorCode::IoError,
                AppErrorCategory::Io,
                format!("IO operation failed: {error}"),
                Some(error.to_string()),
            ),
            AppError::Ffmpeg(error) => Self::new(
                AppErrorCode::FfmpegError,
                AppErrorCategory::Toolchain,
                format!("FFmpeg error: {error}"),
                Some(error.to_string()),
            ),
            AppError::SecureStorage(message) => Self::new(
                AppErrorCode::SecureStorageFailed,
                AppErrorCategory::Resource,
                format!("Secure storage failed: {message}"),
                None,
            ),
            AppError::General(message) => Self::new(
                AppErrorCode::InternalError,
                AppErrorCategory::Internal,
                format!("Operation failed: {message}"),
                None,
            ),
            AppError::Closing | AppError::AlreadyRunning(_) => Self::new(
                AppErrorCode::InternalError,
                AppErrorCategory::Internal,
                error.to_string(),
                None,
            ),
            AppError::Cancellation(message) => Self::new(
                AppErrorCode::ProcessingCancelled,
                AppErrorCategory::Cancellation,
                message.clone(),
                None,
            ),
        }
    }
}

impl specta::Type for AppError {
    fn definition(types: &mut specta::Types) -> specta::datatype::DataType {
        <String as specta::Type>::definition(types)
    }
}
