//! Application error type, serialized to the frontend as a plain string.

use serde::{Serialize, Serializer};

#[derive(Debug, thiserror::Error)]
pub enum AppError {
    #[error("Install ffmpeg to open files that macOS cannot read (brew install ffmpeg)")]
    FfmpegMissing,

    #[error("ffmpeg failed to extract audio: {0}")]
    Ffmpeg(String),

    #[error("could not read audio: {0}")]
    Audio(String),

    #[error("the speech model is not installed ({0}). Download it in Settings → AI Models")]
    ModelNotFound(String),

    #[error("failed to load transcription model: {0}")]
    ModelLoad(String),

    #[error("transcription failed: {0}")]
    Transcribe(String),

    #[error("invalid setting: {0}")]
    InvalidSetting(String),

    #[error("unknown model id: {0}")]
    ModelCatalogNotFound(String),

    #[error("model download failed: {0}")]
    ModelDownload(String),

    #[error("downloaded model failed SHA-256 verification (expected {expected}, got {actual})")]
    ModelShaMismatch { expected: String, actual: String },

    #[error("the speaker model is not installed. Download it in Settings → AI Models")]
    DiarizationModelNotFound,

    #[error("speaker diarization failed: {0}")]
    Diarization(String),

    #[error("transcription store failed: {0}")]
    Store(String),

    #[error("audio capture failed: {0}")]
    Capture(String),

    /// Something else uses the speech model; the text says what to do.
    #[error("{0}")]
    Busy(&'static str),

    #[error("local AI request failed: {0}")]
    Llm(String),

    #[error("{0}")]
    Io(String),
}

pub type Result<T> = std::result::Result<T, AppError>;

impl From<std::io::Error> for AppError {
    fn from(e: std::io::Error) -> Self {
        AppError::Io(e.to_string())
    }
}

// Tauri commands return errors to JS; expose the human-readable message.
impl Serialize for AppError {
    fn serialize<S: Serializer>(&self, serializer: S) -> std::result::Result<S::Ok, S::Error> {
        serializer.serialize_str(&self.to_string())
    }
}
