use whisperpilot_lib::error::AppError;
use whisperpilot_lib::streaming_audio::system_audio_capture_spec;

#[test]
fn streaming_capture_is_system_audio_only_at_the_local_rate() {
    let local = system_audio_capture_spec(16_000).unwrap();
    assert_eq!(local.sample_rate, 16_000);
    assert!(!local.microphone);
    assert!(local.system_audio);
}

#[test]
fn streaming_capture_rejects_rates_the_local_decoders_do_not_use() {
    for rate in [24_000, 44_100] {
        let error = system_audio_capture_spec(rate).unwrap_err();
        assert!(matches!(error, AppError::Capture(_)));
    }
}
