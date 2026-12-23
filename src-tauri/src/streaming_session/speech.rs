//! Finds utterances in live audio with the Silero voice activity model.

use crate::audio::SAMPLE_RATE;
use crate::error::{AppError, Result};
use whisper_rs::{WhisperVadContext, WhisperVadContextParams};

const RATE: usize = SAMPLE_RATE as usize;
/// The model scores speech for blocks of this many samples (32 ms).
pub(super) const FRAME: usize = 512;
/// An utterance never grows beyond this, even when the speaker never pauses.
pub(super) const MAX_UTTERANCE: usize = RATE * 20;

const MAX_FRAMES: usize = MAX_UTTERANCE / FRAME;
const MIN_FRAMES: usize = RATE * 2 / FRAME;
/// A quiet run this long ends an utterance (about 600 ms).
const PAUSE_FRAMES: usize = RATE * 3 / 5 / FRAME;
/// Audio kept before the first speech, so that a soft onset is not cut (256 ms).
const LEAD_IN_FRAMES: usize = 8;
/// Where a cut is looked for when the utterance has reached its limit.
const CUT_SEARCH_FRAMES: usize = RATE * 2 / FRAME;
const CUT_FRAMES: usize = 3;

/// The shortest speech that can be a word (about 100 ms).
const WORD_FRAMES: usize = 3;

const SPEECH: f32 = 0.5;
/// Lower than [`SPEECH`], so that a word fading out is not a pause yet.
const QUIET: f32 = 0.35;

/// Scores consecutive audio. The seam lets tests decide what speech is.
pub(super) trait SpeechDetector {
    /// One probability for each [`FRAME`] of `frames`.
    fn score(&mut self, frames: &[f32]) -> Vec<f32>;
    /// The next audio does not continue the previous one.
    fn reset(&mut self);
}

static MODEL: &[u8] = include_bytes!("../../assets/silero-vad/ggml-silero-v6.2.0.bin");

pub(super) struct SileroDetector {
    vad: Option<WhisperVadContext>,
    /// whisper.cpp clears the model's memory on every call, so each call
    /// starts with this much audio that was already scored.
    recent: Vec<f32>,
}

impl SileroDetector {
    const WARM_UP: usize = FRAME * 32;

    pub(super) fn new() -> Self {
        let vad = load_vad()
            .map_err(|error| log::error!("Speech detection is off: {error}"))
            .ok();
        Self {
            vad,
            recent: Vec::new(),
        }
    }
}

/// whisper-rs loads the model by path only.
fn load_vad() -> Result<WhisperVadContext> {
    let path = std::env::temp_dir().join(format!(
        "whisperpilot-vad-{}-{:?}.bin",
        std::process::id(),
        std::thread::current().id()
    ));
    std::fs::write(&path, MODEL)?;
    let mut params = WhisperVadContextParams::new();
    params.set_n_threads(1);
    params.set_use_gpu(false);
    crate::native_logs::relay_whisper();
    let vad = WhisperVadContext::new(&path.to_string_lossy(), params);
    let _ = std::fs::remove_file(&path);
    vad.map_err(|error| AppError::ModelLoad(format!("Silero VAD: {error}")))
}

impl SpeechDetector for SileroDetector {
    fn score(&mut self, frames: &[f32]) -> Vec<f32> {
        let count = frames.len() / FRAME;
        self.recent.extend_from_slice(frames);
        let scores = self
            .vad
            .as_mut()
            .filter(|_| count > 0)
            .and_then(|vad| {
                vad.detect_speech(&self.recent).ok()?;
                let all = vad.probabilities();
                Some(all[all.len().checked_sub(count)?..].to_vec())
            })
            // Losing speech is worse than decoding silence.
            .unwrap_or_else(|| vec![1.0; count]);
        let excess = self.recent.len().saturating_sub(Self::WARM_UP);
        self.recent.drain(..excess);
        scores
    }

    fn reset(&mut self) {
        self.recent.clear();
    }
}

/// An utterance ready to be decoded for good.
pub(super) struct Utterance {
    pub start_sample: u64,
    pub samples: Vec<f32>,
    /// Cut in the middle of speech because of [`MAX_UTTERANCE`].
    pub is_forced: bool,
}

/// Audio that is not committed yet. Silence before speech is dropped.
pub(super) struct SpeechBuffer<S> {
    detector: S,
    samples: Vec<f32>,
    start_sample: u64,
    /// For each whole frame of `samples`.
    scores: Vec<f32>,
}

impl<S: SpeechDetector> SpeechBuffer<S> {
    pub(super) fn new(detector: S) -> Self {
        Self {
            detector,
            samples: Vec::new(),
            start_sample: 0,
            scores: Vec::new(),
        }
    }

    pub(super) fn samples(&self) -> &[f32] {
        &self.samples
    }

    pub(super) fn start_sample(&self) -> u64 {
        self.start_sample
    }

    pub(super) fn has_speech(&self) -> bool {
        self.scores.iter().any(|score| *score >= SPEECH)
    }

    /// Enough speech for a short word, and more than a click.
    pub(super) fn has_word(&self) -> bool {
        let speech = self.scores.iter().filter(|score| **score >= SPEECH);
        speech.count() >= WORD_FRAMES
    }

    /// Add silence up to `len` samples. No audio may follow.
    pub(super) fn pad(&mut self, len: usize) {
        self.samples.resize(self.samples.len().max(len), 0.0);
    }

    /// Drop everything; the next audio starts at `start_sample`.
    pub(super) fn restart(&mut self, start_sample: u64) {
        self.detector.reset();
        self.samples.clear();
        self.scores.clear();
        self.start_sample = start_sample;
    }

    pub(super) fn push(&mut self, samples: &[f32]) {
        self.samples.extend_from_slice(samples);
        let scored = self.scores.len() * FRAME;
        let whole = self.samples.len() / FRAME * FRAME;
        self.scores
            .extend(self.detector.score(&self.samples[scored..whole]));
        self.drop_leading_silence();
    }

    pub(super) fn take_utterance(&mut self) -> Option<Utterance> {
        let (frames, is_forced) = self.boundary()?;
        let utterance = Utterance {
            start_sample: self.start_sample,
            samples: self.samples[..frames * FRAME].to_vec(),
            is_forced,
        };
        self.drop_frames(frames);
        self.drop_leading_silence();
        Some(utterance)
    }

    /// How many frames the first utterance has, once its end is known.
    fn boundary(&self) -> Option<(usize, bool)> {
        let mut quiet = 0;
        for (index, score) in self.scores.iter().take(MAX_FRAMES).enumerate() {
            quiet = if *score < QUIET { quiet + 1 } else { 0 };
            if quiet >= PAUSE_FRAMES && index + 1 >= MIN_FRAMES && self.has_speech() {
                return Some((index + 1, false));
            }
        }
        if self.scores.len() < MAX_FRAMES {
            return None;
        }
        let search = &self.scores[MAX_FRAMES - CUT_SEARCH_FRAMES..MAX_FRAMES];
        let (offset, quietest) = search
            .windows(CUT_FRAMES)
            .map(|frames| frames.iter().sum::<f32>() / CUT_FRAMES as f32)
            .enumerate()
            .min_by(|left, right| left.1.total_cmp(&right.1))?;
        if quietest >= SPEECH {
            return Some((MAX_FRAMES, true));
        }
        let cut = MAX_FRAMES - CUT_SEARCH_FRAMES + offset + CUT_FRAMES / 2 + 1;
        Some((cut, false))
    }

    fn drop_leading_silence(&mut self) {
        let silent = self
            .scores
            .iter()
            .position(|score| *score >= SPEECH)
            .unwrap_or(self.scores.len());
        self.drop_frames(silent.saturating_sub(LEAD_IN_FRAMES));
    }

    fn drop_frames(&mut self, count: usize) {
        self.scores.drain(..count);
        self.samples.drain(..count * FRAME);
        self.start_sample += (count * FRAME) as u64;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Scores each frame by its first sample.
    struct Scripted;

    impl SpeechDetector for Scripted {
        fn score(&mut self, frames: &[f32]) -> Vec<f32> {
            frames.chunks_exact(FRAME).map(|frame| frame[0]).collect()
        }
        fn reset(&mut self) {}
    }

    fn buffer(runs: &[(f32, usize)]) -> SpeechBuffer<Scripted> {
        let mut buffer = SpeechBuffer::new(Scripted);
        for (score, frames) in runs {
            buffer.push(&vec![*score; frames * FRAME]);
        }
        buffer
    }

    #[test]
    fn silence_before_speech_is_dropped_except_for_a_short_lead_in() {
        let buffer = buffer(&[(0.0, 100), (0.9, 10)]);

        assert_eq!(buffer.samples().len(), (LEAD_IN_FRAMES + 10) * FRAME);
        assert_eq!(
            buffer.start_sample(),
            ((100 - LEAD_IN_FRAMES) * FRAME) as u64
        );
    }

    #[test]
    fn endless_silence_never_becomes_an_utterance_and_takes_no_memory() {
        let mut buffer = buffer(&[(0.2, MAX_FRAMES * 3)]);

        assert!(buffer.take_utterance().is_none());
        assert_eq!(buffer.samples().len(), LEAD_IN_FRAMES * FRAME);
    }

    #[test]
    fn a_pause_ends_an_utterance_and_the_rest_stays() {
        let mut buffer = buffer(&[(0.9, 100), (0.1, PAUSE_FRAMES), (0.9, 5)]);

        let utterance = buffer.take_utterance().expect("the pause ends it");

        assert_eq!(utterance.samples.len(), (100 + PAUSE_FRAMES) * FRAME);
        assert!(!utterance.is_forced);
        assert_eq!(buffer.samples().len(), 5 * FRAME);
        assert!(buffer.take_utterance().is_none());
    }

    #[test]
    fn a_fading_word_or_a_short_break_does_not_end_an_utterance() {
        let mut buffer = buffer(&[
            (0.9, 100),
            (0.4, PAUSE_FRAMES * 2),
            (0.1, PAUSE_FRAMES - 1),
            (0.9, 5),
        ]);

        assert!(buffer.take_utterance().is_none());
    }

    #[test]
    fn a_short_answer_waits_until_the_minimum_length() {
        let mut buffer = buffer(&[(0.9, 5), (0.0, PAUSE_FRAMES)]);
        assert!(buffer.take_utterance().is_none());

        buffer.push(&vec![0.0; MIN_FRAMES * FRAME]);

        assert!(buffer.take_utterance().is_some());
    }

    #[test]
    fn speech_without_pauses_is_cut_in_its_quietest_moment() {
        let dip = MAX_FRAMES - 30;
        let mut buffer = buffer(&[(0.9, dip), (0.1, CUT_FRAMES), (0.9, 100)]);

        let utterance = buffer.take_utterance().expect("the limit is reached");

        assert_eq!(utterance.samples.len(), (dip + 2) * FRAME);
        assert!(!utterance.is_forced);
    }

    #[test]
    fn speech_without_any_quiet_moment_is_cut_at_the_limit() {
        let mut buffer = buffer(&[(0.9, MAX_FRAMES + 10)]);

        let utterance = buffer.take_utterance().expect("the limit is reached");

        assert_eq!(utterance.samples.len(), MAX_UTTERANCE);
        assert!(utterance.is_forced);
        assert_eq!(buffer.start_sample(), MAX_UTTERANCE as u64);
    }

    #[test]
    fn the_bundled_model_hears_no_speech_in_silence_noise_or_a_tone() {
        let mut noise = 1_u32;
        let second = |at: &mut dyn FnMut(usize) -> f32| (0..RATE).map(at).collect::<Vec<_>>();
        for sound in [
            vec![0.0; RATE],
            second(&mut |_| {
                noise = noise.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
                (noise >> 16) as f32 / 65_536.0 * 0.02 - 0.01
            }),
            second(&mut |index| (index as f32 * 0.17).sin() * 0.05),
        ] {
            let mut detector = SileroDetector::new();
            assert!(detector.vad.is_some(), "the bundled model loads");

            let scores = detector.score(&sound[..RATE / FRAME * FRAME]);

            assert_eq!(scores.len(), RATE / FRAME);
            assert!(scores.iter().all(|score| *score < SPEECH), "{scores:?}");
        }
    }
}
