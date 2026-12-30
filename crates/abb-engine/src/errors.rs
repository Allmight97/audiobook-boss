use std::{fmt, path::PathBuf};

use abb_media_pipeline::errors::{AppErrorCode, AppErrorEnvelope, MediaError};

#[derive(Debug)]
pub enum AppError {
    Media(MediaError),
    FileValidation(String),
    InvalidInput(String),
    StaleIntent(String),
    Io(std::io::Error),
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
            Self::FileValidation(_)
            | Self::InvalidInput(_)
            | Self::StaleIntent(_)
            | Self::SecureStorage(_)
            | Self::General(_)
            | Self::Cancellation(_)
            | Self::Closing
            | Self::AlreadyRunning(_) => None,
        }
    }
}

impl From<MediaError> for AppError {
    fn from(error: MediaError) -> Self {
        match error {
            MediaError::FileValidation(message) => Self::FileValidation(message),
            MediaError::InvalidInput(message) => Self::InvalidInput(message),
            MediaError::Io(error) => Self::Io(error),
            MediaError::Cancellation(message) => Self::Cancellation(message),
            other @ (MediaError::Ffmpeg(_)
            | MediaError::TempDirectoryCreation(_)
            | MediaError::ResourceCleanup(_)
            | MediaError::General(_)
            | MediaError::ImageProcessing(_)) => Self::Media(other),
        }
    }
}

impl From<std::io::Error> for AppError {
    fn from(error: std::io::Error) -> Self {
        Self::Io(error)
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
        let code = match error {
            AppError::Media(media) => return Self::from(media),
            AppError::FileValidation(_) => AppErrorCode::FileValidationFailed,
            AppError::InvalidInput(_) => AppErrorCode::InvalidInput,
            AppError::StaleIntent(_) => AppErrorCode::StaleIntent,
            AppError::Io(_) => AppErrorCode::IoError,
            AppError::SecureStorage(_) => AppErrorCode::SecureStorageFailed,
            AppError::General(_) | AppError::Closing | AppError::AlreadyRunning(_) => {
                AppErrorCode::InternalError
            }
            AppError::Cancellation(_) => AppErrorCode::ProcessingCancelled,
        };
        Self {
            code,
            message: error.to_string(),
        }
    }
}
