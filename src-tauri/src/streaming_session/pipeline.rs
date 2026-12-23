//! The live decode loop: audio chunks in, partial and committed text out.

use super::speech::{SileroDetector, SpeechBuffer, SpeechDetector, Utterance};
use super::{ResultSender, SessionDecodeProfile, SessionDecoder, WindowResult, WindowResultKind};
use crate::audio::SAMPLE_RATE;
use crate::error::{AppError, Result};
use crate::streaming_audio::CapturedAudioChunk;
use crate::transcribe;
use std::borrow::Cow;
use std::sync::mpsc::Receiver;

const RATE: usize = SAMPLE_RATE as usize;
/// Provisional text is decoded again after this much new audio, which keeps it
/// live without backlogging the local model.
pub(super) const PARTIAL_STEP: usize = RATE * 2;
/// The least audio that is decoded. A shorter last word is padded with silence.
pub(super) const MIN_DECODABLE: usize = RATE / 2;
/// Audio replayed ahead of the next window after a cut in the middle of speech.
const REPLAYED: usize = RATE * 3 / 4;

/// The end of a window that was cut in the middle of speech.
pub(super) struct Replay {
    samples: Vec<f32>,
    end_sample: u64,
}

/// Nobody receives the results any more, so the loop ends.
struct Closed;

/// Blocking decode loop; call from `spawn_blocking` while holding the claim.
/// A decoder that could not be created fails every window instead of the
/// session. `starting_window_index` and `timeline_start_ms`
/// continue a resumed session.
pub fn run_windowed_decode_from(
    decoder: Result<Box<dyn SessionDecoder>>,
    samples_rx: Receiver<CapturedAudioChunk>,
    results_tx: ResultSender,
    starting_window_index: u64,
    timeline_start_ms: u64,
) {
    let pipeline = Pipeline {
        // Kept as a message because `AppError` is not `Clone`.
        decoder: decoder.map_err(|error| error.to_string()),
        audio: SpeechBuffer::new(SileroDetector::new()),
        results_tx,
        window_index: starting_window_index,
        timeline_start_ms,
        expected_sample: 0,
        partial_len: 0,
        context: String::new(),
        replay: None,
    };
    pipeline.run(samples_rx);
}

pub(super) struct Pipeline<S> {
    pub decoder: std::result::Result<Box<dyn SessionDecoder>, String>,
    pub audio: SpeechBuffer<S>,
    pub results_tx: ResultSender,
    pub window_index: u64,
    pub timeline_start_ms: u64,
    /// Where the next chunk starts unless capture lost audio.
    pub expected_sample: u64,
    /// Length of the utterance at its last provisional decode.
    pub partial_len: usize,
    /// The end of the confirmed text, given to the model as a prompt.
    pub context: String,
    pub replay: Option<Replay>,
}

impl<S: SpeechDetector> Pipeline<S> {
    pub(super) fn run(mut self, samples_rx: Receiver<CapturedAudioChunk>) {
        for chunk in samples_rx {
            if self.accept(chunk).is_err() {
                return;
            }
        }
        if self.audio.has_word() {
            self.audio.pad(MIN_DECODABLE);
        }
        let _ = self.flush();
    }

    fn accept(&mut self, chunk: CapturedAudioChunk) -> std::result::Result<(), Closed> {
        if chunk.start_sample > self.expected_sample {
            self.report_gap(chunk.start_sample)?;
        }
        let known = (self.expected_sample - chunk.start_sample) as usize;
        if let Some(new) = chunk.samples.get(known..) {
            self.audio.push(new);
            self.expected_sample += new.len() as u64;
        }
        while let Some(utterance) = self.audio.take_utterance() {
            self.commit(utterance)?;
        }
        self.show_partial()?;
        if chunk.captured_end_sample > self.expected_sample {
            self.report_gap(chunk.captured_end_sample)?;
        }
        Ok(())
    }

    fn commit(&mut self, utterance: Utterance) -> std::result::Result<(), Closed> {
        let result = self.decode(
            &utterance.samples,
            utterance.start_sample,
            WindowResultKind::Committed,
        );
        if let Ok(transcription) = &result.outcome {
            transcribe::append_context(&mut self.context, transcription);
        }
        self.results_tx.send(result).map_err(|_| Closed)?;
        self.window_index += 1;
        self.partial_len = 0;
        let can_replay = self
            .decoder
            .as_ref()
            .is_ok_and(|decoder| decoder.uses_boundary_overlap());
        let Utterance {
            start_sample,
            samples,
            is_forced,
        } = utterance;
        self.replay = (is_forced && can_replay).then(|| Replay {
            samples: samples[samples.len() - REPLAYED..].to_vec(),
            end_sample: start_sample + samples.len() as u64,
        });
        Ok(())
    }

    fn show_partial(&mut self) -> std::result::Result<(), Closed> {
        let len = self.audio.samples().len();
        if len < self.partial_len + PARTIAL_STEP || !self.audio.has_speech() {
            return Ok(());
        }
        let samples = self.audio.samples().to_vec();
        let start = self.audio.start_sample();
        let result = self.decode(&samples, start, WindowResultKind::Partial);
        self.partial_len = len;
        self.results_tx.send(result).map_err(|_| Closed)
    }

    /// Commit what is left before a gap or at the end of the session.
    fn flush(&mut self) -> std::result::Result<(), Closed> {
        if self.audio.has_speech() && self.audio.samples().len() >= MIN_DECODABLE {
            let rest = Utterance {
                start_sample: self.audio.start_sample(),
                samples: self.audio.samples().to_vec(),
                is_forced: false,
            };
            self.commit(rest)?;
        }
        Ok(())
    }

    /// Capture lost the audio from the expected position up to `end_sample`.
    fn report_gap(&mut self, end_sample: u64) -> std::result::Result<(), Closed> {
        let is_too_short = self.audio.has_speech() && self.audio.samples().len() < MIN_DECODABLE;
        // Speech too short to decode is part of what was lost.
        let start_sample = if is_too_short {
            self.audio.start_sample()
        } else {
            self.expected_sample
        };
        self.flush()?;
        let gap = WindowResult {
            kind: WindowResultKind::Gap,
            window_index: self.window_index,
            start_ms: self.position_ms(start_sample),
            end_ms: self
                .position_ms(end_sample)
                .max(self.position_ms(start_sample) + 1),
            outcome: Err(AppError::Capture(
                "Meeting transcript has a gap because live audio processing was overloaded.".into(),
            )),
        };
        self.results_tx.send(gap).map_err(|_| Closed)?;
        self.window_index += 1;
        self.expected_sample = end_sample;
        self.audio.restart(end_sample);
        self.partial_len = 0;
        self.replay = None;
        Ok(())
    }

    fn decode(
        &mut self,
        samples: &[f32],
        start_sample: u64,
        kind: WindowResultKind,
    ) -> WindowResult {
        let profile = match kind {
            WindowResultKind::Partial => SessionDecodeProfile::FastPartial,
            _ => SessionDecodeProfile::Quality,
        };
        // After a pause the audio does not continue the cut any more.
        let replayed = self
            .replay
            .as_ref()
            .filter(|replay| replay.end_sample == start_sample)
            .map_or(&[][..], |replay| &replay.samples);
        let audio = if replayed.is_empty() {
            Cow::Borrowed(samples)
        } else {
            Cow::Owned([replayed, samples].concat())
        };
        let context = (!self.context.is_empty()).then_some(self.context.as_str());
        let mut outcome = match self.decoder.as_mut() {
            Ok(decoder) => decoder.decode_window(&audio, context, profile),
            Err(message) => Err(AppError::Transcribe(message.clone())),
        };
        let has_timestamps = self
            .decoder
            .as_ref()
            .is_ok_and(|decoder| decoder.has_reliable_segment_timestamps());
        if let (Ok(transcription), true, false) =
            (outcome.as_mut(), has_timestamps, replayed.is_empty())
        {
            transcribe::remove_timestamped_audio_overlap(
                transcription,
                samples_to_ms(replayed.len() as u64),
            );
        }
        let start_ms = self.position_ms(start_sample);
        WindowResult {
            kind,
            window_index: self.window_index,
            start_ms,
            end_ms: start_ms + samples_to_ms(samples.len() as u64),
            outcome,
        }
    }

    fn position_ms(&self, sample: u64) -> u64 {
        self.timeline_start_ms + samples_to_ms(sample)
    }
}

pub(super) fn samples_to_ms(samples: u64) -> u64 {
    samples * 1_000 / SAMPLE_RATE as u64
}
