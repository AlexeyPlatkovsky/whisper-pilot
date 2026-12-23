//! Application error type, serialized to the frontend as a plain string.

use serde::{Serialize, Serializer};

#[derive(Debug, thiserror::Error)]
pub enum AppError {
    #[error("macOS cannot read this file. Install ffmpeg to open it (brew install ffmpeg)")]
    FfmpegMissing,

    #[error("ffmpeg failed to extract audio: {0}")]
    Ffmpeg(String),

    #[error("could not read audio: {0}")]
    Audio(String),

    #[error("transcription model not found at {0} — set WHISPERPILOT_MODEL_PATH")]
    ModelNotFound(String),

    #[error("failed to load transcription model: {0}")]
    ModelLoad(String),

    #[error("transcription failed: {0}")]
    Transcribe(String),

    #[error("transcription stopped")]
    Cancelled,

    #[error("invalid setting: {0}")]
    InvalidSetting(String),

    #[error("unknown model id: {0}")]
    ModelCatalogNotFound(String),

    #[error("model download failed: {0}")]
    ModelDownload(String),

    #[error("downloaded model failed SHA-256 verification (expected {expected}, got {actual})")]
    ModelShaMismatch { expected: String, actual: String },

    #[error("diarization model asset problem: {0}")]
    DiarizationAsset(String),

    #[error("speaker diarization failed: {0}")]
    Diarization(String),

    #[error("transcription store failed: {0}")]
    Store(String),

    #[error("meeting audio capture failed: {0}")]
    Capture(String),

    #[error("local AI request failed: {0}")]
    Llm(String),

    #[error("a translation is already in progress; retry shortly")]
    TranslationBusy,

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
