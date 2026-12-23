//! Model-specific implementations of the Streaming decoder seam.

use super::{SessionDecodeProfile, SessionDecoder};
use crate::error::AppError;
use crate::transcribe::{self, Transcription};
use std::sync::Arc;
use whisper_rs::{WhisperContext, WhisperState};

const WHISPER_PUNCTUATION_SEED: &str =
    "Здравствуйте! Это пример текста с правильной пунктуацией. Hello! This text uses correct punctuation.";

/// The production [`SessionDecoder`]: owns the session's single
/// `WhisperState`, created once via [`WhisperSessionDecoder::new`] and reused
/// for every window.
pub struct WhisperSessionDecoder {
    state: WhisperState,
}

impl WhisperSessionDecoder {
    pub fn new(ctx: &WhisperContext) -> crate::error::Result<Self> {
        let state = ctx
            .create_state()
            .map_err(|e| AppError::Transcribe(e.to_string()))?;
        Ok(Self { state })
    }
}

impl SessionDecoder for WhisperSessionDecoder {
    fn decode_window(
        &mut self,
        samples: &[f32],
        context: Option<&str>,
        profile: SessionDecodeProfile,
    ) -> crate::error::Result<Transcription> {
        let prompt = whisper_streaming_prompt(context);
        transcribe::transcribe_with_state(&mut self.state, samples, Some(&prompt), profile)
    }

    fn has_reliable_segment_timestamps(&self) -> bool {
        true
    }
}

pub(super) fn whisper_streaming_prompt(context: Option<&str>) -> String {
    match context.filter(|value| !value.trim().is_empty()) {
        Some(context) => format!("{WHISPER_PUNCTUATION_SEED} {}", context.trim()),
        None => WHISPER_PUNCTUATION_SEED.to_string(),
    }
}

#[cfg(target_os = "macos")]
impl SessionDecoder for Arc<crate::qwen_gguf_asr::QwenGgufAsrModel> {
    fn decode_window(
        &mut self,
        samples: &[f32],
        context: Option<&str>,
        _profile: SessionDecodeProfile,
    ) -> crate::error::Result<Transcription> {
        self.transcribe_window_with_context(samples, context)
    }
}

/// The model takes no prompt and has one decode quality.
impl SessionDecoder for Arc<crate::gigaam_asr::GigaAmModel> {
    fn decode_window(
        &mut self,
        samples: &[f32],
        _context: Option<&str>,
        _profile: SessionDecodeProfile,
    ) -> crate::error::Result<Transcription> {
        self.transcribe_window(samples)
    }

    fn uses_boundary_overlap(&self) -> bool {
        false
    }
}
