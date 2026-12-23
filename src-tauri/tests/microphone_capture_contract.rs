use std::f32::consts::TAU;
use whisperpilot_lib::microphone_audio::{BandlimitedChunkResampler, ReusableMicrophoneBufferPool};

const INFO_PLIST: &str = include_str!("../Info.plist");

fn assert_samples_close(actual: &[f32], expected: &[f32]) {
    assert_eq!(actual.len(), expected.len());
    for (index, (actual, expected)) in actual.iter().zip(expected).enumerate() {
        assert!(
            (actual - expected).abs() <= 1e-6,
            "sample {index} differs: actual={actual}, expected={expected}"
        );
    }
}

fn sine(sample_rate: u32, frequency: f32, frames: usize) -> Vec<f32> {
    (0..frames)
        .map(|frame| (TAU * frequency * frame as f32 / sample_rate as f32).sin())
        .collect()
}

fn rms(samples: &[f32]) -> f32 {
    (samples.iter().map(|sample| sample * sample).sum::<f32>() / samples.len() as f32).sqrt()
}

fn resample_all(source_rate: u32, target_rate: u32, input: &[f32]) -> Vec<f32> {
    let mut resampler = BandlimitedChunkResampler::new(source_rate, target_rate).unwrap();
    let mut output = resampler.push_f32(input).unwrap().samples;
    output.extend(resampler.finish().unwrap().samples);
    output
}

fn i16_to_f32(sample: i16) -> f32 {
    f32::from(sample) / 32_768.0
}

#[test]
fn a_dropped_chunk_returns_its_buffer_to_the_next_callback() {
    let mut pool = ReusableMicrophoneBufferPool::new(2, 4, 1).unwrap();
    let first = pool
        .prepare_from(&[0.0_f32, 1.0, -1.0, 1.0], |sample| sample)
        .unwrap();
    assert_samples_close(first.samples(), &[0.5, 0.0]);
    let storage = first.samples().as_ptr();
    assert!(
        pool.prepare_from(&[0.0_f32, 0.0], |sample| sample).is_err(),
        "a callback must not allocate while the consumer holds every buffer"
    );

    drop(first);

    let second = pool
        .prepare_from(&[0_i16, 16_384, -16_384, 16_384, 0, 0], i16_to_f32)
        .unwrap();
    assert_samples_close(second.samples(), &[0.25, 0.0, 0.0]);
    assert_eq!(second.samples().as_ptr(), storage);
}

#[test]
fn a_malformed_callback_does_not_cost_a_buffer() {
    assert!(ReusableMicrophoneBufferPool::new(0, 4, 1).is_err());
    let mut pool = ReusableMicrophoneBufferPool::new(2, 2, 1).unwrap();

    let partial_frame = pool.prepare_from(&[0.0_f32, 0.0, 0.5], |sample| sample);
    let oversized = pool.prepare_from(&[0.0_f32; 6], |sample| sample);

    assert!(partial_frame.is_err() && oversized.is_err());
    assert!(pool.prepare_from(&[0.0_f32; 4], |sample| sample).is_ok());
}

#[test]
fn bandlimited_resampler_finishes_exact_target_lengths_with_monotonic_clock() {
    let input = sine(48_000, 1_000.0, 4_800);

    for (target_rate, expected_len) in [(16_000, 1_600), (24_000, 2_400)] {
        let mut resampler = BandlimitedChunkResampler::new(48_000, target_rate).unwrap();
        let chunks = [
            resampler.push_f32(&input[..1_777]).unwrap(),
            resampler.push_f32(&input[1_777..]).unwrap(),
            resampler.finish().unwrap(),
        ];

        let mut next_start = 0_u64;
        for chunk in &chunks {
            assert_eq!(chunk.start_sample, next_start);
            assert_eq!(
                chunk.captured_end_sample,
                chunk.start_sample + chunk.samples.len() as u64
            );
            next_start = chunk.captured_end_sample;
        }
        assert_eq!(next_start, expected_len);
    }
}

#[test]
fn bandlimited_resampling_is_equivalent_for_split_and_one_shot_input() {
    let input: Vec<f32> = sine(48_000, 1_000.0, 4_800)
        .into_iter()
        .zip(sine(48_000, 6_000.0, 4_800))
        .map(|(low, high)| low * 0.75 + high * 0.25)
        .collect();
    let expected = resample_all(48_000, 16_000, &input);

    let mut split = BandlimitedChunkResampler::new(48_000, 16_000).unwrap();
    let mut actual = Vec::new();
    for callback in [
        &input[..701],
        &input[701..2_309],
        &input[2_309..4_111],
        &input[4_111..],
    ] {
        actual.extend(split.push_f32(callback).unwrap().samples);
    }
    actual.extend(split.finish().unwrap().samples);

    assert_samples_close(&actual, &expected);
}

#[test]
fn same_rate_bandlimited_resampler_is_an_exact_passthrough() {
    let input = vec![-1.0, -0.25, 0.0, 0.5, 1.0];
    let mut resampler = BandlimitedChunkResampler::new(16_000, 16_000).unwrap();

    let chunk = resampler.push_f32(&input).unwrap();
    let tail = resampler.finish().unwrap();

    assert_eq!(chunk.start_sample, 0);
    assert_eq!(chunk.captured_end_sample, input.len() as u64);
    assert_eq!(chunk.samples, input);
    assert_eq!(tail.start_sample, input.len() as u64);
    assert_eq!(tail.captured_end_sample, input.len() as u64);
    assert!(tail.samples.is_empty());
}

#[test]
fn downsampling_strongly_attenuates_frequencies_above_target_nyquist() {
    let in_band = resample_all(48_000, 16_000, &sine(48_000, 1_000.0, 48_000));
    let above_nyquist = resample_all(48_000, 16_000, &sine(48_000, 12_000.0, 48_000));

    let in_band_rms = rms(&in_band);
    let rejected_rms = rms(&above_nyquist);
    assert!(
        in_band_rms > 0.5,
        "in-band RMS was unexpectedly low: {in_band_rms}"
    );
    assert!(
        rejected_rms < in_band_rms * 0.2,
        "12 kHz should be rejected before 16 kHz decimation: in-band RMS={in_band_rms}, rejected RMS={rejected_rms}"
    );
}

#[test]
fn bandlimited_resampler_rejects_zero_sample_rates() {
    assert!(BandlimitedChunkResampler::new(0, 16_000).is_err());
    assert!(BandlimitedChunkResampler::new(48_000, 0).is_err());
}

#[test]
fn bundle_declares_recorder_specific_microphone_usage() {
    assert!(INFO_PLIST.contains("<key>NSMicrophoneUsageDescription</key>"));
    assert!(INFO_PLIST.contains(
        "WhisperPilot records microphone audio for local Recorder transcription and playback."
    ));
}

#[cfg(target_os = "macos")]
#[test]
fn disconnected_consumer_is_an_actionable_capture_failure() {
    use whisperpilot_lib::microphone_audio::{
        microphone_delivery_failure, MicrophoneCaptureFailureKind,
    };
    use whisperpilot_lib::streaming_audio::QueueSendOutcome;

    let failure = microphone_delivery_failure(QueueSendOutcome::Disconnected)
        .expect("a disconnected Recorder consumer must stop capture");

    assert_eq!(
        failure.kind,
        MicrophoneCaptureFailureKind::DownstreamDisconnected
    );
    assert!(failure.message.contains("consumer"));
    assert!(microphone_delivery_failure(QueueSendOutcome::Sent).is_none());
}

#[cfg(target_os = "macos")]
#[test]
#[ignore = "requires explicit microphone consent and audible input"]
fn real_default_microphone_emits_native_rate_non_silent_audio() {
    use std::sync::mpsc::sync_channel;
    use std::time::{Duration, Instant};
    use whisperpilot_lib::microphone_audio::MicrophoneCaptureSession;

    let (samples_tx, samples_rx) = sync_channel(32);
    let capture = MicrophoneCaptureSession::start(samples_tx)
        .expect("the default microphone should start after explicit consent");
    assert_eq!(capture.info.sample_rate, capture.info.source_sample_rate);

    let deadline = Instant::now() + Duration::from_secs(5);
    let mut observed_non_silent = false;
    while Instant::now() < deadline {
        let Ok(chunk) = samples_rx.recv_timeout(Duration::from_millis(250)) else {
            continue;
        };
        observed_non_silent |= chunk.samples().iter().any(|sample| sample.abs() > 0.000_1);
        if observed_non_silent {
            break;
        }
    }
    drop(capture.session);

    assert!(
        observed_non_silent,
        "the microphone delivered only silence; verify macOS permission and speak during the test"
    );
}
