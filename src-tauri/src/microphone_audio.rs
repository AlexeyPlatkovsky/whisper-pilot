//! Microphone audio preparation for Recorder capture.
//!
//! Native input callbacks are downmixed to mono without changing the hardware
//! sample rate. Engine-specific consumers can then derive a band-limited
//! stream at the exact rate their ASR contract requires.

use std::fmt;
use std::sync::mpsc::{sync_channel, Receiver, SyncSender};

mod resampler;
#[cfg(any(target_os = "macos", test))]
mod stall;

pub use resampler::BandlimitedChunkResampler;
#[cfg(target_os = "macos")]
pub(crate) use resampler::RESAMPLER_INPUT_CHUNK_FRAMES;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MicrophoneAudioError(pub(crate) String);

impl fmt::Display for MicrophoneAudioError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(&self.0)
    }
}

impl std::error::Error for MicrophoneAudioError {}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum MicrophoneBufferPoolError {
    InvalidAudio(MicrophoneAudioError),
    Exhausted,
}

impl fmt::Display for MicrophoneBufferPoolError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::InvalidAudio(error) => error.fmt(formatter),
            Self::Exhausted => formatter.write_str("microphone callback buffer pool is exhausted"),
        }
    }
}

impl std::error::Error for MicrophoneBufferPoolError {}

/// A read-only native-rate mono chunk. Dropping it returns its storage to the
/// callback, so no consumer can keep or change the buffer.
pub struct PooledMicrophoneSamples {
    samples: Vec<f32>,
    recycler: SyncSender<Vec<f32>>,
}

impl PooledMicrophoneSamples {
    pub fn samples(&self) -> &[f32] {
        &self.samples
    }
}

impl Drop for PooledMicrophoneSamples {
    fn drop(&mut self) {
        let _ = self.recycler.try_send(std::mem::take(&mut self.samples));
    }
}

/// The buffers that the real-time callback fills. They are all allocated up
/// front: an empty pool or an oversized callback is an error, never a new
/// allocation.
pub struct ReusableMicrophoneBufferPool {
    channels: usize,
    frame_capacity: usize,
    available: Receiver<Vec<f32>>,
    recycler: SyncSender<Vec<f32>>,
}

impl ReusableMicrophoneBufferPool {
    pub fn new(
        channels: usize,
        frame_capacity: usize,
        buffer_count: usize,
    ) -> Result<Self, MicrophoneAudioError> {
        if channels == 0 || frame_capacity == 0 || buffer_count == 0 {
            return Err(MicrophoneAudioError(format!(
                "microphone callback pool needs channels, frames and buffers, got {channels}, {frame_capacity} and {buffer_count}"
            )));
        }
        let (recycler, available) = sync_channel(buffer_count);
        for _ in 0..buffer_count {
            recycler
                .try_send(Vec::with_capacity(frame_capacity))
                .expect("the pool has room for each of its buffers");
        }
        Ok(Self {
            channels,
            frame_capacity,
            available,
            recycler,
        })
    }

    /// Downmixes one callback to mono in a buffer from the pool.
    pub fn prepare_from<T: Copy>(
        &mut self,
        interleaved_samples: &[T],
        to_f32: impl Fn(T) -> f32,
    ) -> Result<PooledMicrophoneSamples, MicrophoneBufferPoolError> {
        let invalid =
            |message| MicrophoneBufferPoolError::InvalidAudio(MicrophoneAudioError(message));
        if !interleaved_samples.len().is_multiple_of(self.channels) {
            return Err(invalid(format!(
                "microphone callback returned {} samples for {} channels",
                interleaved_samples.len(),
                self.channels
            )));
        }
        let frames = interleaved_samples.len() / self.channels;
        if frames > self.frame_capacity {
            return Err(invalid(format!(
                "microphone callback returned {frames} frames, exceeding the preallocated capacity of {}",
                self.frame_capacity
            )));
        }
        let mut samples = self
            .available
            .try_recv()
            .map_err(|_| MicrophoneBufferPoolError::Exhausted)?;
        samples.clear();
        samples.extend(
            interleaved_samples
                .chunks_exact(self.channels)
                .map(|frame| {
                    frame.iter().copied().map(&to_f32).sum::<f32>() / self.channels as f32
                }),
        );
        Ok(PooledMicrophoneSamples {
            samples,
            recycler: self.recycler.clone(),
        })
    }
}

#[cfg(target_os = "macos")]
mod platform {
    use super::stall::{StallDetector, POLL_INTERVAL};
    use super::*;
    use crate::error::{AppError, Result};
    use crate::microphone_permission::{self, MicrophonePermissionStatus};
    use crate::streaming_audio::QueueSendOutcome;
    use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
    use cpal::{FromSample, Sample, SampleFormat, SizedSample};
    use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
    use std::sync::mpsc::{sync_channel, Receiver, SyncSender, TrySendError};
    use std::sync::{Arc, Weak};
    use std::time::Instant;

    const ERROR_QUEUE_CAPACITY: usize = 4;
    const CALLBACK_FRAME_CAPACITY: usize = 8_192;
    /// Callbacks that may wait for the audio writer: over 5 seconds at the
    /// usual 512 frames, so a slow disk does not end the recording.
    pub const CAPTURE_QUEUE_CAPACITY: usize = 512;
    /// One more buffer than the queue holds, for the callback being filled.
    const CALLBACK_BUFFER_POOL_SIZE: usize = CAPTURE_QUEUE_CAPACITY + 1;

    #[derive(Debug, Clone, Copy, PartialEq, Eq)]
    pub enum MicrophoneCaptureFailureKind {
        DeviceUnavailable,
        UnsupportedFormat,
        InputInterrupted,
        CaptureOverloaded,
        DownstreamDisconnected,
    }

    #[derive(Debug, Clone, PartialEq, Eq)]
    pub struct MicrophoneCaptureFailure {
        pub kind: MicrophoneCaptureFailureKind,
        pub message: String,
    }

    /// Maps bounded-queue delivery into Recorder lifecycle failures without
    /// touching a device, keeping overload/disconnect behavior testable.
    pub fn microphone_delivery_failure(
        outcome: QueueSendOutcome,
    ) -> Option<MicrophoneCaptureFailure> {
        match outcome {
            QueueSendOutcome::Sent => None,
            QueueSendOutcome::DroppedNewest => Some(MicrophoneCaptureFailure {
                kind: MicrophoneCaptureFailureKind::CaptureOverloaded,
                message: "Recorder audio processing fell behind; recording stopped to avoid silent data loss"
                    .into(),
            }),
            QueueSendOutcome::Disconnected => Some(MicrophoneCaptureFailure {
                kind: MicrophoneCaptureFailureKind::DownstreamDisconnected,
                message: "Recorder audio consumer disconnected; recording stopped to avoid invisible capture"
                    .into(),
            }),
        }
    }

    #[derive(Debug, Clone, PartialEq, Eq)]
    pub struct MicrophoneCaptureInfo {
        pub device_name: String,
        pub source_sample_rate: u32,
        pub source_channels: u16,
        pub sample_rate: u32,
    }

    pub struct MicrophoneCaptureStart {
        pub session: MicrophoneCaptureSession,
        pub failures: Receiver<MicrophoneCaptureFailure>,
        pub info: MicrophoneCaptureInfo,
    }

    /// Owns the native stream. Dropping this value synchronously releases the
    /// input device; CPAL's callback never waits for ASR or persistence.
    pub struct MicrophoneCaptureSession {
        _stream: cpal::Stream,
        /// The device watch ends when this last strong reference is dropped.
        _callbacks: Arc<AtomicU64>,
    }

    /// Reports the first failure of one capture and ignores later ones.
    #[derive(Clone)]
    struct FailureReporter {
        tx: SyncSender<MicrophoneCaptureFailure>,
        reported: Arc<AtomicBool>,
    }

    impl FailureReporter {
        fn has_failed(&self) -> bool {
            self.reported.load(Ordering::Acquire)
        }

        fn report_once(&self, kind: MicrophoneCaptureFailureKind, message: &str) {
            if self.reported.swap(true, Ordering::AcqRel) {
                return;
            }
            let failure = MicrophoneCaptureFailure {
                kind,
                message: message.to_string(),
            };
            match self.tx.try_send(failure) {
                Ok(()) | Err(TrySendError::Disconnected(_)) => {}
                Err(TrySendError::Full(_)) => {
                    log::warn!("microphone failure queue is full; keeping the first failure");
                }
            }
        }
    }

    /// What the input callbacks tell the non-realtime side.
    #[derive(Clone)]
    struct CallbackSignals {
        failures: FailureReporter,
        callbacks: Arc<AtomicU64>,
    }

    /// See [`super::stall`] for why the stream itself cannot be trusted here.
    fn watch_for_lost_device(callbacks: Weak<AtomicU64>, failures: FailureReporter) {
        std::thread::spawn(move || {
            let mut detector = StallDetector::new(Instant::now());
            loop {
                std::thread::sleep(POLL_INTERVAL);
                let Some(callbacks) = callbacks.upgrade() else {
                    return;
                };
                if detector.is_stalled(callbacks.load(Ordering::Relaxed), Instant::now()) {
                    failures.report_once(
                        MicrophoneCaptureFailureKind::DeviceUnavailable,
                        "the microphone stopped sending audio; check the input device. The recording up to this point is saved",
                    );
                    return;
                }
            }
        });
    }

    impl MicrophoneCaptureSession {
        /// Side-effect-free input preflight. This resolves the same default
        /// device/configuration used by `start` without opening a stream, so
        /// Recorder can validate permission, model and device before creating
        /// a durable session or audio artifact.
        pub fn probe_default_input() -> Result<MicrophoneCaptureInfo> {
            require_authorized_permission()?;
            let host = cpal::default_host();
            let device = host.default_input_device().ok_or_else(|| {
                AppError::Capture(
                    "no microphone input device is available; connect one and retry".into(),
                )
            })?;
            capture_info(&device)
        }

        /// Opens the current system-default input only after the explicit
        /// Recorder permission request returned `authorized`. Capture itself
        /// fails closed for every other status and never presents TCC.
        pub fn start(
            samples_tx: SyncSender<PooledMicrophoneSamples>,
        ) -> Result<MicrophoneCaptureStart> {
            require_authorized_permission()?;
            let host = cpal::default_host();
            let device = host.default_input_device().ok_or_else(|| {
                AppError::Capture(
                    "no microphone input device is available; connect one and retry".into(),
                )
            })?;
            let info = capture_info(&device)?;
            let supported_config = device.default_input_config().map_err(|error| {
                AppError::Capture(format!(
                    "the default microphone format is unavailable: {error}"
                ))
            })?;
            let sample_format = supported_config.sample_format();
            let config = supported_config.config();
            let (failure_tx, failures) = sync_channel(ERROR_QUEUE_CAPACITY);
            let signals = CallbackSignals {
                failures: FailureReporter {
                    tx: failure_tx,
                    reported: Arc::new(AtomicBool::new(false)),
                },
                callbacks: Arc::new(AtomicU64::new(0)),
            };

            let stream = match sample_format {
                SampleFormat::I8 => {
                    build_input_stream::<i8>(&device, &config, samples_tx, signals.clone())
                }
                SampleFormat::I16 => {
                    build_input_stream::<i16>(&device, &config, samples_tx, signals.clone())
                }
                SampleFormat::I24 => {
                    build_input_stream::<cpal::I24>(&device, &config, samples_tx, signals.clone())
                }
                SampleFormat::I32 => {
                    build_input_stream::<i32>(&device, &config, samples_tx, signals.clone())
                }
                SampleFormat::I64 => {
                    build_input_stream::<i64>(&device, &config, samples_tx, signals.clone())
                }
                SampleFormat::U8 => {
                    build_input_stream::<u8>(&device, &config, samples_tx, signals.clone())
                }
                SampleFormat::U16 => {
                    build_input_stream::<u16>(&device, &config, samples_tx, signals.clone())
                }
                SampleFormat::U24 => {
                    build_input_stream::<cpal::U24>(&device, &config, samples_tx, signals.clone())
                }
                SampleFormat::U32 => {
                    build_input_stream::<u32>(&device, &config, samples_tx, signals.clone())
                }
                SampleFormat::U64 => {
                    build_input_stream::<u64>(&device, &config, samples_tx, signals.clone())
                }
                SampleFormat::F32 => {
                    build_input_stream::<f32>(&device, &config, samples_tx, signals.clone())
                }
                SampleFormat::F64 => {
                    build_input_stream::<f64>(&device, &config, samples_tx, signals.clone())
                }
                format => {
                    return Err(AppError::Capture(format!(
                        "microphone sample format {format} is not supported; select another input device"
                    )))
                }
            }
            .map_err(|error| {
                AppError::Capture(format!("failed to open the microphone input: {error}"))
            })?;

            stream.play().map_err(|error| {
                AppError::Capture(format!("failed to start microphone capture: {error}"))
            })?;

            let CallbackSignals {
                failures: reporter,
                callbacks,
            } = signals;
            watch_for_lost_device(Arc::downgrade(&callbacks), reporter);

            Ok(MicrophoneCaptureStart {
                session: MicrophoneCaptureSession {
                    _stream: stream,
                    _callbacks: callbacks,
                },
                failures,
                info,
            })
        }
    }

    fn require_authorized_permission() -> Result<()> {
        match microphone_permission::get_microphone_permission_status() {
            MicrophonePermissionStatus::Authorized => Ok(()),
            MicrophonePermissionStatus::NotDetermined => Err(AppError::Capture(
                "microphone access has not been requested; start Recorder from an explicit user action and approve access"
                    .into(),
            )),
            MicrophonePermissionStatus::Denied => Err(AppError::Capture(
                "microphone access is denied; enable WhisperPilot in System Settings > Privacy & Security > Microphone"
                    .into(),
            )),
            MicrophonePermissionStatus::Restricted => Err(AppError::Capture(
                "microphone access is restricted by macOS policy".into(),
            )),
            MicrophonePermissionStatus::Unavailable => Err(AppError::Capture(
                "microphone permission status is unavailable on this system".into(),
            )),
        }
    }

    fn capture_info(device: &cpal::Device) -> Result<MicrophoneCaptureInfo> {
        let device_name = device
            .description()
            .map(|description| description.name().to_string())
            .unwrap_or_else(|_| "Default microphone".to_string());
        let config = device.default_input_config().map_err(|error| {
            AppError::Capture(format!(
                "the default microphone format is unavailable: {error}"
            ))
        })?;
        Ok(MicrophoneCaptureInfo {
            device_name,
            source_sample_rate: config.sample_rate(),
            source_channels: config.channels(),
            sample_rate: config.sample_rate(),
        })
    }

    fn build_input_stream<T>(
        device: &cpal::Device,
        config: &cpal::StreamConfig,
        samples_tx: SyncSender<PooledMicrophoneSamples>,
        signals: CallbackSignals,
    ) -> std::result::Result<cpal::Stream, cpal::BuildStreamError>
    where
        T: Sample + SizedSample,
        f32: FromSample<T>,
    {
        let channels = usize::from(config.channels);
        let mut callback_buffers = ReusableMicrophoneBufferPool::new(
            channels,
            CALLBACK_FRAME_CAPACITY,
            CALLBACK_BUFFER_POOL_SIZE,
        )
        .expect("CPAL returned a non-zero channel count and the pool is non-empty");
        let data_signals = signals.clone();
        device.build_input_stream::<T, _, _>(
            config,
            move |input, _| {
                data_signals.callbacks.fetch_add(1, Ordering::Relaxed);
                if data_signals.failures.has_failed() {
                    return;
                }
                match callback_buffers.prepare_from(input, f32::from_sample) {
                    Ok(chunk) if chunk.samples().is_empty() => {}
                    Ok(chunk) => {
                        let outcome = match samples_tx.try_send(chunk) {
                            Ok(()) => QueueSendOutcome::Sent,
                            Err(TrySendError::Full(_)) => QueueSendOutcome::DroppedNewest,
                            Err(TrySendError::Disconnected(_)) => QueueSendOutcome::Disconnected,
                        };
                        if let Some(failure) = microphone_delivery_failure(outcome) {
                            data_signals.failures.report_once(
                                failure.kind,
                                &failure.message,
                            );
                        }
                    }
                    Err(MicrophoneBufferPoolError::Exhausted) => data_signals.failures.report_once(
                        MicrophoneCaptureFailureKind::CaptureOverloaded,
                        "Recorder callback buffer pool was exhausted; recording stopped to avoid silent data loss",
                    ),
                    Err(error) => data_signals.failures.report_once(
                        MicrophoneCaptureFailureKind::UnsupportedFormat,
                        &format!("microphone input could not be converted: {error}"),
                    ),
                }
            },
            move |error| {
                signals.failures.report_once(
                    MicrophoneCaptureFailureKind::InputInterrupted,
                    &format!("microphone input was interrupted: {error}"),
                );
            },
            None,
        )
    }
}

#[cfg(target_os = "macos")]
pub use platform::{
    microphone_delivery_failure, MicrophoneCaptureFailure, MicrophoneCaptureFailureKind,
    MicrophoneCaptureInfo, MicrophoneCaptureSession, MicrophoneCaptureStart,
    CAPTURE_QUEUE_CAPACITY,
};
