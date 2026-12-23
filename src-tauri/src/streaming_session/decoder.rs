//! Model-specific implementations of the Streaming decoder seam.

use super::{SessionDecodeProfile, SessionDecoder};
use crate::error::AppError;
use crate::transcribe::{self, Transcription};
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
        transcribe::transcribe_with_state_and_prompt_profile(
            &mut self.state,
            samples,
            Some(&prompt),
            profile,
        )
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

/// Window decoder for the GGUF Qwen3-ASR runtime. llama.cpp/MTMD owns audio
/// encoding and language detection; the surrounding window supplies stable
/// session-relative timestamps.
#[cfg(target_os = "macos")]
pub struct QwenGgufSessionDecoder {
    model: std::sync::Arc<crate::qwen_gguf_asr::QwenGgufAsrModel>,
}

#[cfg(target_os = "macos")]
impl QwenGgufSessionDecoder {
    pub fn new(model: std::sync::Arc<crate::qwen_gguf_asr::QwenGgufAsrModel>) -> Self {
        Self { model }
    }
}

#[cfg(target_os = "macos")]
impl SessionDecoder for QwenGgufSessionDecoder {
    fn decode_window(
        &mut self,
        samples: &[f32],
        context: Option<&str>,
        _profile: SessionDecodeProfile,
    ) -> crate::error::Result<Transcription> {
        self.model.transcribe_window_with_context(samples, context)
    }
}

/// Window decoder for GigaAM. The model takes no prompt and has one decode
/// quality, so both arguments that steer Whisper are unused.
pub struct GigaAmSessionDecoder {
    model: std::sync::Arc<crate::gigaam_asr::GigaAmModel>,
}

impl GigaAmSessionDecoder {
    pub fn new(model: std::sync::Arc<crate::gigaam_asr::GigaAmModel>) -> Self {
        Self { model }
    }
}

impl SessionDecoder for GigaAmSessionDecoder {
    fn decode_window(
        &mut self,
        samples: &[f32],
        _context: Option<&str>,
        _profile: SessionDecodeProfile,
    ) -> crate::error::Result<Transcription> {
        self.model.transcribe_window(samples)
    }

    fn uses_boundary_overlap(&self) -> bool {
        false
    }
}
