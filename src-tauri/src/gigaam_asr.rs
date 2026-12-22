//! GigaAM v4 (Russian/English) inference through sherpa-onnx's offline
//! transducer. The model returns text only, so segment times are the bounds of
//! the decode windows chosen here.

use crate::error::{AppError, Result};
use crate::transcribe::{Segment, Transcription, UNDETECTED_LANGUAGE};
use sherpa_rs::transducer::{TransducerConfig, TransducerRecognizer};
use std::ops::Range;
use std::path::PathBuf;
use std::sync::Mutex;

const RATE: usize = crate::audio::SAMPLE_RATE as usize;
/// The encoder attends over its whole input, so memory grows quadratically with
/// length: a 3-minute file in one pass peaked near 6 GB. Keep windows short.
const MAX_WINDOW: usize = RATE * 20;
const MIN_WINDOW: usize = RATE * 10;
const PAUSE: usize = RATE * 3 / 10;
const PAUSE_STEP: usize = RATE / 10;
/// Shorter input yields no feature frames, which the native decoder rejects.
const MIN_DECODABLE: usize = RATE / 10;
const THREADS: i32 = 4;

/// Loaded recognizer. sherpa-onnx decoding needs `&mut`, so calls take turns.
pub struct GigaAmModel {
    recognizer: Mutex<TransducerRecognizer>,
}

impl GigaAmModel {
    /// `paths` follow the catalog's asset order: encoder, decoder, joiner, tokens.
    pub(crate) fn load(paths: &[PathBuf]) -> Result<Self> {
        let [encoder, decoder, joiner, tokens] = paths else {
            return Err(AppError::ModelLoad(
                "GigaAM requires an encoder, decoder, joiner and token table".into(),
            ));
        };
        let utf8 = |path: &PathBuf| {
            path.to_str()
                .map(str::to_owned)
                .ok_or_else(|| AppError::ModelLoad("GigaAM model path is not valid UTF-8".into()))
        };
        let recognizer = TransducerRecognizer::new(TransducerConfig {
            encoder: utf8(encoder)?,
            decoder: utf8(decoder)?,
            joiner: utf8(joiner)?,
            tokens: utf8(tokens)?,
            model_type: "nemo_transducer".into(),
            decoding_method: "greedy_search".into(),
            sample_rate: crate::audio::SAMPLE_RATE as i32,
            feature_dim: 64,
            num_threads: THREADS,
            provider: Some("cpu".into()),
            ..TransducerConfig::default()
        })
        .map_err(|error| AppError::ModelLoad(format!("GigaAM: {error}")))?;
        Ok(Self {
            recognizer: Mutex::new(recognizer),
        })
    }

    /// Decode one bounded window, as the live pipeline supplies them.
    pub(crate) fn transcribe_window(&self, samples: &[f32]) -> Result<Transcription> {
        if samples.len() < MIN_DECODABLE {
            return Ok(window_transcription("", samples.len()));
        }
        let text = self
            .recognizer
            .lock()
            .map_err(|_| AppError::Transcribe("GigaAM decoder is unavailable".into()))?
            .transcribe(crate::audio::SAMPLE_RATE, samples);
        Ok(window_transcription(&text, samples.len()))
    }

    /// Decode a whole recording, window by window.
    pub(crate) fn transcribe_recording(
        &self,
        samples: &[f32],
        on_progress: impl FnMut(i32),
    ) -> Result<Transcription> {
        transcribe_windows(
            samples,
            |window| self.transcribe_window(window),
            on_progress,
        )
    }
}

/// Split into contiguous windows of at most [`MAX_WINDOW`], cutting each in the
/// quietest moment of its second half so that words are not split.
fn window_plan(samples: &[f32]) -> Vec<Range<usize>> {
    let mut windows = Vec::new();
    let mut start = 0;
    while start < samples.len() {
        let end = if samples.len() - start <= MAX_WINDOW {
            samples.len()
        } else {
            let last_cut = (start + MAX_WINDOW - PAUSE / 2).min(samples.len() - RATE);
            (start + MIN_WINDOW..=last_cut)
                .step_by(PAUSE_STEP)
                .min_by(|&a, &b| loudness(samples, a).total_cmp(&loudness(samples, b)))
                .unwrap_or(last_cut)
        };
        windows.push(start..end);
        start = end;
    }
    windows
}

/// Energy of the [`PAUSE`]-long stretch centred on `at`.
fn loudness(samples: &[f32], at: usize) -> f32 {
    let from = at.saturating_sub(PAUSE / 2);
    let to = (at + PAUSE / 2).min(samples.len());
    samples[from..to].iter().map(|sample| sample * sample).sum()
}

/// The model reports no language; its two are told apart by script.
fn text_language(text: &str) -> &'static str {
    let cyrillic = text
        .chars()
        .filter(|c| matches!(c, '\u{0400}'..='\u{04FF}'))
        .count();
    let latin = text.chars().filter(char::is_ascii_alphabetic).count();
    match (cyrillic, latin) {
        (0, 0) => UNDETECTED_LANGUAGE,
        _ if cyrillic >= latin => "ru",
        _ => "en",
    }
}

fn window_transcription(text: &str, sample_count: usize) -> Transcription {
    let text = text.trim();
    let segments = (!text.is_empty())
        .then(|| Segment {
            start_ms: 0,
            end_ms: samples_to_ms(sample_count),
            text: text.to_string(),
            speaker_id: None,
        })
        .into_iter()
        .collect();
    Transcription {
        segments,
        language: text_language(text).to_string(),
    }
}

fn transcribe_windows(
    samples: &[f32],
    mut decode: impl FnMut(&[f32]) -> Result<Transcription>,
    mut on_progress: impl FnMut(i32),
) -> Result<Transcription> {
    let windows = window_plan(samples);
    let total = windows.len();
    let mut segments = Vec::new();
    for (index, window) in windows.into_iter().enumerate() {
        let offset = samples_to_ms(window.start);
        segments.extend(decode(&samples[window])?.segments.into_iter().map(|mut s| {
            s.start_ms += offset;
            s.end_ms += offset;
            s
        }));
        on_progress(((index + 1) * 100 / total) as i32);
    }
    let text: String = segments.iter().map(|s| s.text.as_str()).collect();
    Ok(Transcription {
        language: text_language(&text).to_string(),
        segments,
    })
}

fn samples_to_ms(samples: usize) -> u64 {
    samples as u64 * 1_000 / RATE as u64
}

#[cfg(test)]
mod tests {
    use super::*;

    fn loud(seconds: usize) -> Vec<f32> {
        vec![0.5; RATE * seconds]
    }

    #[test]
    fn short_audio_is_decoded_as_one_window() {
        assert_eq!(window_plan(&loud(7)), vec![0..RATE * 7]);
        assert!(window_plan(&[]).is_empty());
    }

    #[test]
    fn long_audio_is_split_into_contiguous_bounded_windows() {
        let samples = loud(95);

        let windows = window_plan(&samples);

        assert_eq!(windows.first().map(|w| w.start), Some(0));
        assert_eq!(windows.last().map(|w| w.end), Some(samples.len()));
        assert!(windows.windows(2).all(|pair| pair[0].end == pair[1].start));
        assert!(windows
            .iter()
            .all(|w| w.len() <= RATE * 20 && w.len() >= RATE));
    }

    #[test]
    fn a_window_is_cut_inside_a_pause_rather_than_through_speech() {
        let mut samples = loud(30);
        let pause = RATE * 14..RATE * 14 + RATE / 2;
        samples[pause.clone()].fill(0.0);

        let windows = window_plan(&samples);

        assert!(pause.contains(&windows[0].end));
    }

    #[test]
    fn a_tail_just_past_the_limit_is_never_left_shorter_than_a_second() {
        let samples = vec![0.5; RATE * 20 + 10];

        let windows = window_plan(&samples);

        assert_eq!(windows.len(), 2);
        assert!(windows[1].len() >= RATE);
    }

    #[test]
    fn window_text_is_tagged_with_the_language_of_its_script() {
        assert_eq!(text_language("Открыл pull request вчера"), "ru");
        assert_eq!(text_language("Please update the build"), "en");
        assert_eq!(text_language("42."), "auto");
    }

    #[test]
    fn a_window_becomes_one_segment_spanning_it_and_silence_becomes_none() {
        let spoken = window_transcription("  Привет. ", RATE * 3);

        assert_eq!(spoken.segments.len(), 1);
        assert_eq!(spoken.segments[0].text, "Привет.");
        assert_eq!(
            (spoken.segments[0].start_ms, spoken.segments[0].end_ms),
            (0, 3_000)
        );
        assert_eq!(spoken.language, "ru");
        assert!(window_transcription("   ", RATE).segments.is_empty());
    }

    #[test]
    fn recording_segments_sit_on_the_source_timeline_and_skip_silent_windows() {
        let samples = loud(50);
        let windows = window_plan(&samples);
        let mut call = 0;
        let mut progress = Vec::new();

        let result = transcribe_windows(
            &samples,
            |window| {
                call += 1;
                let text = if call == 2 { "" } else { "слово" };
                Ok(window_transcription(text, window.len()))
            },
            |percent| progress.push(percent),
        )
        .unwrap();

        assert_eq!(call, windows.len());
        assert_eq!(result.segments.len(), windows.len() - 1);
        let last = result.segments.last().unwrap();
        assert_eq!(last.end_ms, 50_000);
        assert_eq!(
            last.start_ms,
            windows.last().unwrap().start as u64 * 1_000 / RATE as u64
        );
        assert_eq!(result.language, "ru");
        assert_eq!(progress.last(), Some(&100));
    }

    fn fixtures() -> Option<(GigaAmModel, Vec<f32>)> {
        let (Ok(dir), Ok(audio)) = (
            std::env::var("GIGAAM_MODEL_DIR"),
            std::env::var("GIGAAM_TEST_AUDIO"),
        ) else {
            eprintln!("SKIP: set GIGAAM_MODEL_DIR and GIGAAM_TEST_AUDIO for the real GigaAM gate");
            return None;
        };
        let files = [
            "encoder.int8.onnx",
            "decoder.onnx",
            "joiner.onnx",
            "tokens.txt",
        ];
        let paths: Vec<PathBuf> = files.iter().map(|f| PathBuf::from(&dir).join(f)).collect();
        let samples = crate::audio::load_samples(std::path::Path::new(&audio)).expect("audio");
        Some((GigaAmModel::load(&paths).expect("load GigaAM"), samples))
    }

    /// The live modes feed natural utterances through the shared pipeline.
    #[test]
    fn real_gigaam_live_pipeline_commits_text_when_fixture_paths_are_available() {
        use crate::streaming_audio::CapturedAudioChunk;
        use crate::streaming_session::{
            result_channel, run_windowed_decode_from, GigaAmSessionDecoder, WindowResultKind,
        };

        let Some((model, samples)) = fixtures() else {
            return;
        };
        let (samples_tx, samples_rx) = std::sync::mpsc::channel();
        let (results_tx, results_rx) = result_channel();
        for (index, chunk) in samples.chunks(RATE / 10).enumerate() {
            let start_sample = (index * (RATE / 10)) as u64;
            samples_tx
                .send(CapturedAudioChunk {
                    start_sample,
                    captured_end_sample: start_sample + chunk.len() as u64,
                    samples: chunk.to_vec(),
                })
                .expect("queue audio");
        }
        drop(samples_tx);
        let decoder = std::thread::spawn(move || {
            let model = std::sync::Arc::new(model);
            run_windowed_decode_from(
                move || Ok(GigaAmSessionDecoder::new(model)),
                samples_rx,
                results_tx,
                0,
                0,
            );
        });

        let mut committed = Vec::new();
        while let Ok(result) = results_rx.recv() {
            let transcription = result.outcome.expect("window decode");
            if result.kind != WindowResultKind::Partial {
                assert!(result.end_ms - result.start_ms <= 20_500);
                committed.extend(transcription.segments.into_iter().map(|s| s.text));
            }
        }
        decoder.join().expect("decoder thread");

        assert!(committed.len() > 1, "{committed:?}");
        if let Ok(out) = std::env::var("GIGAAM_LIVE_TRANSCRIPT_OUT") {
            std::fs::write(out, committed.join(" ")).expect("write transcript");
        }
    }

    /// Real-model gate. `GIGAAM_MODEL_DIR` holds the four catalog files and
    /// `GIGAAM_TEST_AUDIO` is a speech recording longer than one window.
    #[test]
    fn real_gigaam_smoke_when_fixture_paths_are_available() {
        let (Ok(dir), Ok(audio)) = (
            std::env::var("GIGAAM_MODEL_DIR"),
            std::env::var("GIGAAM_TEST_AUDIO"),
        ) else {
            eprintln!("SKIP: set GIGAAM_MODEL_DIR and GIGAAM_TEST_AUDIO for the real GigaAM gate");
            return;
        };
        let files = [
            "encoder.int8.onnx",
            "decoder.onnx",
            "joiner.onnx",
            "tokens.txt",
        ];
        let paths: Vec<PathBuf> = files.iter().map(|f| PathBuf::from(&dir).join(f)).collect();
        let model = GigaAmModel::load(&paths).expect("load GigaAM");

        // Silence and degenerate lengths must come back empty, not crash.
        for samples in [0, 1, MIN_DECODABLE - 1, MIN_DECODABLE, RATE * 2] {
            let silent = model
                .transcribe_window(&vec![0.0; samples])
                .expect("decode");
            assert!(
                silent.segments.is_empty(),
                "{samples}: {:?}",
                silent.segments
            );
        }

        let samples = crate::audio::load_samples(std::path::Path::new(&audio)).expect("audio");
        assert!(
            samples.len() > MAX_WINDOW,
            "use a recording longer than one window"
        );
        let result = model
            .transcribe_recording(&samples, |_| {})
            .expect("decode");

        assert!(result.segments.len() > 1, "{:?}", result.segments);
        assert!(result.segments.iter().all(|s| !s.text.is_empty()));
        assert!(result
            .segments
            .windows(2)
            .all(|pair| pair[0].end_ms <= pair[1].start_ms));
        assert_ne!(result.language, UNDETECTED_LANGUAGE);
    }
}
