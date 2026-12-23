//! Speaker detection with the real model, in the real worker process.
//!
//! Ignored by default: needs the speaker model (Settings → AI Models) and a
//! recording as raw 16 kHz mono f32, for example from
//! `ffmpeg -i talk.m4a -f f32le -ac 1 -ar 16000 talk.f32`. Run with:
//!   WHISPERPILOT_TEST_DIARIZE_SAMPLES=talk.f32 \
//!   cargo test --release --manifest-path src-tauri/Cargo.toml \
//!     --test diarize_integration -- --ignored --nocapture
//! WHISPERPILOT_TEST_DIARIZE_SPEAKERS names the number of speakers to expect,
//! WHISPERPILOT_TEST_DIARIZE_MODELS_DIR another app-support directory.

use std::collections::BTreeMap;
use std::path::PathBuf;
use std::time::{Duration, Instant};

use whisperpilot_lib::diarize::SpeakerTurn;
use whisperpilot_lib::diarize_process::{diarize_isolated, ChildOutcome, DEFAULT_INACTIVITY};

fn app_support_dir() -> PathBuf {
    if let Ok(dir) = std::env::var("WHISPERPILOT_TEST_DIARIZE_MODELS_DIR") {
        return PathBuf::from(dir);
    }
    dirs_next::data_local_dir()
        .unwrap_or_default()
        .join("com.whisperpilot.dev")
}

fn turns_of(samples: &[f32], inactivity: Duration) -> Vec<SpeakerTurn> {
    let worker = PathBuf::from(env!("CARGO_BIN_EXE_whisper-pilot"));
    match diarize_isolated(&worker, &app_support_dir(), samples, inactivity) {
        ChildOutcome::Completed(turns) => turns,
        other => panic!("speaker detection failed: {other:?}"),
    }
}

#[test]
#[ignore]
fn a_recording_comes_back_as_ordered_turns_of_its_speakers() {
    let Ok(path) = std::env::var("WHISPERPILOT_TEST_DIARIZE_SAMPLES") else {
        eprintln!("SKIP: WHISPERPILOT_TEST_DIARIZE_SAMPLES is not set");
        return;
    };
    let samples: Vec<f32> = std::fs::read(&path)
        .expect("read the samples")
        .chunks_exact(4)
        .map(|bytes| f32::from_le_bytes([bytes[0], bytes[1], bytes[2], bytes[3]]))
        .collect();

    let started = Instant::now();
    let turns = turns_of(&samples, DEFAULT_INACTIVITY);

    let mut seconds = BTreeMap::new();
    for turn in &turns {
        *seconds.entry(turn.speaker).or_insert(0) += (turn.end_ms - turn.start_ms) / 1_000;
    }
    eprintln!(
        "{} s of audio in {:?}: {} turns, seconds per speaker {seconds:?}",
        samples.len() / 16_000,
        started.elapsed(),
        turns.len(),
    );
    assert!(turns.iter().all(|turn| turn.end_ms > turn.start_ms));
    assert!(turns
        .windows(2)
        .all(|pair| pair[0].start_ms <= pair[1].start_ms));
    if let Ok(expected) = std::env::var("WHISPERPILOT_TEST_DIARIZE_SPEAKERS") {
        assert_eq!(seconds.len().to_string(), expected);
    }
}

#[test]
#[ignore]
fn audio_without_speech_has_no_turns() {
    for samples in [0, 100, 16_000, 30 * 16_000] {
        let turns = turns_of(&vec![0.0; samples], DEFAULT_INACTIVITY);
        assert!(turns.is_empty(), "{samples} samples of silence: {turns:?}");
    }
}
