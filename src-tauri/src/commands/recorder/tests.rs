use super::pipeline::{
    decoder_exit_failure, live_decode_error_is_reported, record_audio, LIVE_ASR_QUEUE_CAPACITY,
};
use super::quality_pass::unresolved_failure;
use crate::commands::recorder_dto::RecorderSessionSummaryDto;
use crate::error::AppError;
use crate::microphone_audio::{BandlimitedChunkResampler, ReusableMicrophoneBufferPool};
use crate::recorder_audio::{read_caf_metadata, RecorderAudioWriter};
use crate::recorder_store::RecorderStatus;
use crate::streaming_session::WindowResultKind;
use std::sync::mpsc::sync_channel;

#[test]
fn recorder_summary_serializes_draft_state_for_the_renderer() {
    let summary = RecorderSessionSummaryDto {
        id: 7,
        title: "Draft".into(),
        created_at_ms: 10,
        updated_at_ms: 10,
        duration_ms: 0,
        status: RecorderStatus::Completed,
        is_draft: true,
        sample_rate: 48_000,
        recovery_reason: None,
        audio_path: "/tmp/7.caf".into(),
        asr_model_id: "transcription".into(),
        asr_engine: "whisper".into(),
        asr_language: "auto".into(),
    };
    let json = serde_json::to_value(summary).unwrap();
    assert_eq!(json["is_draft"], true);
    assert_eq!(json["status"], "completed");
}

#[test]
fn only_a_lost_committed_window_is_reported_while_recording() {
    assert!(live_decode_error_is_reported(WindowResultKind::Committed));
    assert!(!live_decode_error_is_reported(WindowResultKind::Gap));
    assert!(!live_decode_error_is_reported(WindowResultKind::Partial));
}

/// Records one second in 512-frame callbacks and returns the frames in the file.
fn record_one_second(
    asr_tx: std::sync::mpsc::SyncSender<crate::streaming_audio::CapturedAudioChunk>,
) -> (u64, bool) {
    let temp = tempfile::TempDir::new().unwrap();
    let path = temp.path().join("1.caf");
    let mut writer = RecorderAudioWriter::create(&path, 48_000).unwrap();
    let mut pool = ReusableMicrophoneBufferPool::new(1, 512, 94).unwrap();
    let (samples_tx, samples_rx) = sync_channel(94);
    for frames in std::iter::repeat_n(512, 93).chain([384]) {
        samples_tx
            .send(
                pool.prepare_from(&[0.25_f32; 512][..frames], |sample| sample)
                    .unwrap(),
            )
            .unwrap();
    }
    drop(samples_tx);
    let resampler = BandlimitedChunkResampler::new(48_000, 16_000).unwrap();

    let is_live_text_complete = record_audio(samples_rx, &mut writer, resampler, asr_tx).unwrap();

    let path = writer.finalize().unwrap();
    let frames = read_caf_metadata(&path).unwrap().frames;
    (frames, is_live_text_complete)
}

#[test]
fn a_slow_live_decoder_never_blocks_the_recording() {
    let (asr_tx, _asr_rx) = sync_channel(1);

    assert_eq!(record_one_second(asr_tx), (48_000, false));
}

#[test]
fn the_live_queue_holds_a_minute_that_the_decoder_has_not_read() {
    let (asr_tx, asr_rx) = sync_channel(LIVE_ASR_QUEUE_CAPACITY);

    assert_eq!(record_one_second(asr_tx), (48_000, true));

    // The resampler tail comes only once, at the end of a recording.
    let chunks_per_second = asr_rx.iter().count() - 1;
    assert!(chunks_per_second > 0);
    assert!(chunks_per_second * 60 <= LIVE_ASR_QUEUE_CAPACITY);
}

#[test]
fn a_dead_live_decoder_does_not_end_the_recording() {
    let (asr_tx, asr_rx) = sync_channel(1);
    drop(asr_rx);

    assert_eq!(record_one_second(asr_tx), (48_000, false));
}

#[test]
fn a_finished_quality_pass_settles_an_earlier_failure() {
    let failure = || Some("the live decoder stopped".to_string());

    assert_eq!(unresolved_failure(failure(), &Ok(())), None);
    assert_eq!(
        unresolved_failure(failure(), &Err(AppError::Transcribe("no model".into()))),
        failure()
    );
    assert_eq!(
        unresolved_failure(None, &Err(AppError::Transcribe("no model".into()))),
        None,
        "the live text of a clean recording is usable without the quality pass"
    );
}

#[test]
fn a_decoder_panic_is_reported() {
    let outcome = std::panic::catch_unwind(|| panic!("decoder failure"));
    let message = decoder_exit_failure(&outcome).expect("a panic must be reported");
    assert!(message.contains("recording continues"));
}
