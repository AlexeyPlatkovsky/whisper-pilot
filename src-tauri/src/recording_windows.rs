//! Splits a whole recording for models that decode a bounded piece at a time.
//! Such models return text only, so a segment's times are its window's bounds.

use crate::error::Result;
use crate::transcribe::{Transcription, UNDETECTED_LANGUAGE};
use std::ops::Range;

const RATE: usize = crate::audio::SAMPLE_RATE as usize;
const PAUSE: usize = RATE * 3 / 10;
const PAUSE_STEP: usize = RATE / 10;

/// Contiguous windows of at most `longest` samples. Each cut falls in the
/// quietest moment of the window's second half, so that words are not split.
fn window_plan(samples: &[f32], longest: usize) -> Vec<Range<usize>> {
    let mut windows = Vec::new();
    let mut start = 0;
    while start < samples.len() {
        let end = if samples.len() - start <= longest {
            samples.len()
        } else {
            let last_cut = (start + longest - PAUSE / 2).min(samples.len() - RATE);
            (start + longest / 2..=last_cut)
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

/// Decode `samples` window by window. The language is the first one a window
/// reports.
pub(crate) fn transcribe_recording(
    samples: &[f32],
    longest_window: usize,
    mut decode: impl FnMut(&[f32]) -> Result<Transcription>,
    mut on_progress: impl FnMut(i32),
) -> Result<Transcription> {
    let windows = window_plan(samples, longest_window);
    let total = windows.len();
    let mut recording = Transcription {
        segments: Vec::new(),
        language: UNDETECTED_LANGUAGE.to_string(),
    };
    for (index, window) in windows.into_iter().enumerate() {
        let offset = window.start as u64 * 1_000 / RATE as u64;
        let decoded = decode(&samples[window])?;
        if recording.language == UNDETECTED_LANGUAGE {
            recording.language = decoded.language;
        }
        recording
            .segments
            .extend(decoded.segments.into_iter().map(|mut segment| {
                segment.start_ms += offset;
                segment.end_ms += offset;
                segment
            }));
        on_progress(((index + 1) * 100 / total) as i32);
    }
    Ok(recording)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::transcribe::Segment;

    const LONGEST: usize = RATE * 20;

    fn loud(seconds: usize) -> Vec<f32> {
        vec![0.5; RATE * seconds]
    }

    #[test]
    fn short_audio_is_decoded_as_one_window() {
        assert_eq!(window_plan(&loud(7), LONGEST), vec![0..RATE * 7]);
        assert!(window_plan(&[], LONGEST).is_empty());
    }

    #[test]
    fn long_audio_is_split_into_contiguous_bounded_windows() {
        let samples = loud(95);

        let windows = window_plan(&samples, LONGEST);

        assert_eq!(windows.first().map(|w| w.start), Some(0));
        assert_eq!(windows.last().map(|w| w.end), Some(samples.len()));
        assert!(windows.windows(2).all(|pair| pair[0].end == pair[1].start));
        assert!(windows.iter().all(|w| (RATE..=LONGEST).contains(&w.len())));
    }

    #[test]
    fn a_window_is_cut_inside_a_pause_rather_than_through_speech() {
        let mut samples = loud(30);
        let pause = RATE * 14..RATE * 14 + RATE / 2;
        samples[pause.clone()].fill(0.0);

        assert!(pause.contains(&window_plan(&samples, LONGEST)[0].end));
    }

    #[test]
    fn a_tail_just_past_the_limit_is_never_left_shorter_than_a_second() {
        let windows = window_plan(&vec![0.5; LONGEST + 10], LONGEST);

        assert_eq!(windows.len(), 2);
        assert!(windows[1].len() >= RATE);
    }

    #[test]
    fn segments_sit_on_the_source_timeline_and_silent_windows_add_none() {
        let samples = loud(50);
        let windows = window_plan(&samples, LONGEST);
        let mut call = 0;
        let mut progress = Vec::new();

        let result = transcribe_recording(
            &samples,
            LONGEST,
            |window| {
                call += 1;
                let is_silent = call == 1;
                Ok(Transcription {
                    segments: (!is_silent)
                        .then(|| Segment {
                            start_ms: 0,
                            end_ms: window.len() as u64 * 1_000 / RATE as u64,
                            text: "слово".into(),
                            speaker_id: None,
                        })
                        .into_iter()
                        .collect(),
                    language: if is_silent { "auto" } else { "ru" }.into(),
                })
            },
            |percent| progress.push(percent),
        )
        .unwrap();

        assert_eq!(call, windows.len());
        assert_eq!(result.segments.len(), windows.len() - 1);
        let last = result.segments.last().unwrap();
        assert_eq!(last.end_ms, 50_000);
        let last_window = windows.last().unwrap();
        assert_eq!(
            last.start_ms,
            last_window.start as u64 * 1_000 / RATE as u64
        );
        assert_eq!(result.language, "ru");
        assert_eq!(progress.last(), Some(&100));
    }
}
