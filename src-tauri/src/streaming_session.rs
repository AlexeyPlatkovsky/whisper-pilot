//! Live decode for Meeting and Recorder. See the Meeting Decode/Session
//! Pipeline section of `docs/architecture/meeting.md`.

use crate::transcribe::{self, Transcription};

#[path = "streaming_session/claim.rs"]
mod claim;
#[path = "streaming_session/decoder.rs"]
mod decoder;
#[path = "streaming_session/pipeline.rs"]
mod pipeline;
#[path = "streaming_session/results.rs"]
mod results;
#[path = "streaming_session/speech.rs"]
mod speech;
pub use claim::{
    current_whisper_user, release_whisper_busy, try_claim_recorder, try_claim_streaming,
    WhisperUsageGuard, WhisperUser,
};
pub use decoder::GigaAmSessionDecoder;
#[cfg(target_os = "macos")]
pub use decoder::QwenGgufSessionDecoder;
pub use decoder::WhisperSessionDecoder;
pub use pipeline::run_windowed_decode_from;
pub use results::{
    result_channel, ResultQueueTerminalError, ResultReceiver, ResultSender,
    COMMITTED_RESULT_QUEUE_CAPACITY,
};

/// One decoded window, or the error it failed with (fail-open — the session
/// keeps running either way). `decode_ms` supports the still-outstanding
/// feasibility spike measuring real per-window latency.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WindowResultKind {
    Partial,
    Committed,
    Gap,
}

pub type SessionDecodeProfile = transcribe::DecodeProfile;

pub struct WindowResult {
    pub kind: WindowResultKind,
    pub window_index: u64,
    pub start_ms: u64,
    pub end_ms: u64,
    pub decode_ms: u64,
    pub outcome: crate::error::Result<Transcription>,
}

/// Decodes one window at a time for a streaming session's whole lifetime.
/// The seam that lets the decode loop own "one whisper state per session"
/// (WP-82) while tests substitute a model-free double.
pub trait SessionDecoder {
    fn decode_window(
        &mut self,
        samples: &[f32],
        context: Option<&str>,
        profile: SessionDecodeProfile,
    ) -> crate::error::Result<Transcription>;

    /// Whether segment timestamps are precise enough to prove that a segment
    /// belongs wholly to prepended boundary-overlap audio.
    fn has_reliable_segment_timestamps(&self) -> bool {
        false
    }

    /// Whether the audio before a forced cut is replayed ahead of the next
    /// window. A decoder with neither timestamps nor a context prompt cannot
    /// tell that the replayed words were already committed.
    fn uses_boundary_overlap(&self) -> bool {
        true
    }
}

#[cfg(test)]
mod tests;
