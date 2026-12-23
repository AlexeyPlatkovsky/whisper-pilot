//! Recorder IPC facade and microphone-capture worker.

#[cfg(target_os = "macos")]
use super::recorder_dto::open_dto;
pub(crate) use super::recorder_dto::{RecorderSessionDto, RecorderSessionSummaryDto};
use crate::error::{AppError, Result};
#[cfg(target_os = "macos")]
use crate::recorder_audio::{ms_to_samples, RecorderAudioWriter};
use crate::recorder_store::RecorderSessionId;
#[cfg(target_os = "macos")]
use crate::recorder_store::{RecorderSession, RecorderStore, RecorderTranscriptUpdate};
use crate::state::AppState;
#[cfg(target_os = "macos")]
use std::path::PathBuf;
use tauri::State;

#[path = "recorder/library.rs"]
pub(crate) mod library;
pub(crate) use library::open_recorder_session;

#[cfg(target_os = "macos")]
#[path = "recorder/lifecycle.rs"]
mod lifecycle;
#[cfg(target_os = "macos")]
pub(crate) use lifecycle::{start_recorder_impl, stop_recorder_impl};
#[cfg(target_os = "macos")]
#[path = "recorder/integration.rs"]
mod integration;
#[cfg(target_os = "macos")]
#[path = "recorder/quality_pass.rs"]
mod quality_pass;
#[cfg(target_os = "macos")]
pub(super) use integration::{begin_recorder_capture, emit_error, emit_session};
#[cfg(target_os = "macos")]
pub(crate) use integration::{handle_global_shortcut, setup_recorder};
#[path = "recorder/export.rs"]
mod export;

#[cfg(target_os = "macos")]
use crate::events::RecorderPartialEvent;
#[cfg(target_os = "macos")]
use crate::microphone_audio::{
    BandlimitedChunkResampler, PooledMicrophoneSamples, RESAMPLER_INPUT_CHUNK_FRAMES,
};
#[cfg(target_os = "macos")]
use crate::streaming_audio::CapturedAudioChunk;
#[cfg(target_os = "macos")]
use crate::streaming_session;
#[cfg(target_os = "macos")]
use std::sync::mpsc::{sync_channel, Receiver, SyncSender};
#[cfg(target_os = "macos")]
use tauri::{Emitter, Manager};

#[cfg(target_os = "macos")]
/// A minute of 48 kHz audio, like Meeting: the live decoder may need seconds
/// for one window and must not lose the audio that arrives meanwhile.
const LIVE_ASR_QUEUE_CAPACITY: usize = 60 * 48_000 / RESAMPLER_INPUT_CHUNK_FRAMES + 1;
#[cfg(target_os = "macos")]
pub(super) const CAPTION_WINDOW_LABEL: &str = "recorder-caption";

pub(super) fn ensure_recorder_session_is_not_live(
    app: &tauri::AppHandle,
    id: RecorderSessionId,
) -> Result<()> {
    // Only macOS can capture, so elsewhere no session is ever live.
    #[cfg(not(target_os = "macos"))]
    let _ = (app, id);
    #[cfg(target_os = "macos")]
    {
        use crate::live_capture::{LiveCapturePhase, LiveCaptureSource};

        let snapshot = app
            .state::<AppState>()
            .live_capture
            .lock()
            .map_err(|_| AppError::Capture("live capture coordinator lock is poisoned".into()))?
            .snapshot();
        if snapshot.source == Some(LiveCaptureSource::Recorder)
            && snapshot.session_id == Some(id)
            && !matches!(
                snapshot.phase,
                LiveCapturePhase::Idle | LiveCapturePhase::Error
            )
        {
            return Err(AppError::Store(format!(
                "Recorder session {id} cannot be changed while capture is active"
            )));
        }
    }
    Ok(())
}

#[cfg(target_os = "macos")]
fn finish_recorder_capture(app: &tauri::AppHandle, generation: u64) {
    let transition = app
        .state::<AppState>()
        .live_capture
        .lock()
        .ok()
        .and_then(|mut coordinator| coordinator.finish_stop(generation).ok());
    if let Some(snapshot) = transition {
        let _ = app.emit("live_capture_state", snapshot);
    }
}

#[cfg(target_os = "macos")]
pub(super) fn fail_recorder_capture(app: &tauri::AppHandle, generation: u64, message: &str) {
    let runtime = app
        .state::<AppState>()
        .live_capture
        .lock()
        .ok()
        .and_then(|mut coordinator| coordinator.fail(generation, message.to_string()).ok())
        .and_then(|(snapshot, runtime)| {
            let _ = app.emit("live_capture_state", snapshot);
            runtime
        });
    drop(runtime);
}

#[cfg(target_os = "macos")]
struct RecorderFinalizationChannels {
    tail_persisted_tx: std::sync::mpsc::Sender<()>,
    audio_finalized_rx: Receiver<Result<PathBuf>>,
    decoder_finished_rx: Receiver<Option<String>>,
    terminal_failure_rx: Receiver<String>,
}

#[cfg(target_os = "macos")]
fn drive_recorder_results(
    app: tauri::AppHandle,
    app_support_dir: PathBuf,
    session: RecorderSession,
    generation: u64,
    results_rx: streaming_session::ResultReceiver,
    finalization: RecorderFinalizationChannels,
    quality_model: RecorderDecoderModel,
) {
    // The first problem of this capture. The quality pass settles it unless the
    // text cannot be rebuilt from the saved audio.
    let mut failure: Option<String> = None;
    // This worker owns one SQLite handle for its entire commit loop. Opening a
    // new connection for every transcript window creates avoidable schema and
    // locking work precisely while the microphone pipeline needs to keep up.
    let store = match RecorderStore::open_runtime(&app_support_dir) {
        Ok(store) => Some(store),
        Err(error) => {
            failure = Some(format!(
                "Recorder transcript storage could not be opened: {error}"
            ));
            None
        }
    };
    let mut partial_revision = 0_u64;
    while let Ok(result) = results_rx.recv() {
        let (text, language) = match result.outcome {
            Ok(transcription) => (
                transcription
                    .segments
                    .iter()
                    .map(|segment| segment.text.as_str())
                    .collect::<Vec<_>>()
                    .join(" "),
                transcription.language,
            ),
            Err(error) => {
                if live_decode_error_is_reported(result.kind) {
                    report_once(&app, session.id, &mut failure, error.to_string());
                }
                continue;
            }
        };
        if result.kind == streaming_session::WindowResultKind::Partial {
            partial_revision = partial_revision.saturating_add(1);
            let _ = app.emit(
                "recorder_partial",
                RecorderPartialEvent {
                    session_id: session.id,
                    revision: partial_revision,
                    text,
                },
            );
            continue;
        }
        let update = RecorderTranscriptUpdate::Committed {
            start_sample: ms_to_samples(result.start_ms, session.sample_rate),
            end_sample: ms_to_samples(result.end_ms, session.sample_rate),
            text,
            language,
        };
        let saved = store
            .as_ref()
            .ok_or_else(|| AppError::Store("Recorder transcript storage is unavailable".into()))
            .and_then(|store| store.apply_transcript_update(session.id, update));
        match saved {
            Ok(Some(segment)) => {
                let _ = app.emit("recorder_segment_committed", segment);
            }
            Ok(None) => {}
            Err(error) => {
                let message = format!("Recorder transcript could not be saved: {error}");
                report_once(&app, session.id, &mut failure, message);
                break;
            }
        }
    }

    match finalization.decoder_finished_rx.recv() {
        Ok(None) => {}
        Ok(Some(message)) => report_once(&app, session.id, &mut failure, message),
        Err(_) => report_once(&app, session.id, &mut failure, LIVE_DECODER_STOPPED.into()),
    }
    for message in finalization.terminal_failure_rx {
        failure.get_or_insert(message);
    }

    let _ = finalization.tail_persisted_tx.send(());
    let finalized_audio = finalization
        .audio_finalized_rx
        .recv()
        .unwrap_or_else(|_| Err(AppError::Audio("Recorder audio writer disconnected".into())));
    match finalized_audio {
        Err(error) => failure = Some(format!("Recorder audio could not be finalized: {error}")),
        Ok(_) => {
            // A capture that ended without Stop is still marked as recording.
            let refined = RecorderStore::open_runtime(&app_support_dir)
                .and_then(|store| store.mark_finalizing(session.id))
                .and_then(|session| {
                    emit_session(&app, &app_support_dir, session.id);
                    quality_pass::refine_recorder_transcript(
                        &app_support_dir,
                        &session,
                        &quality_model,
                    )
                });
            if let Err(error) = &refined {
                log::warn!(
                    "Recorder {}: quality pass failed; keeping the live transcript: {error}",
                    session.id
                );
            }
            failure = quality_pass::unresolved_failure(failure, &refined);
        }
    }
    match (store.as_ref(), failure) {
        (Some(store), None) => {
            if let Err(error) = store.mark_completed(session.id) {
                let message = format!("Recorder final status could not be saved: {error}");
                let _ = store.mark_recoverable(session.id, &message);
                emit_error(&app, Some(session.id), message);
            }
        }
        (Some(store), Some(message)) => {
            let _ = store.mark_recoverable(session.id, &message);
            emit_error(&app, Some(session.id), message);
        }
        (None, _) => emit_error(
            &app,
            Some(session.id),
            "Recorder storage is unavailable; audio was preserved for recovery",
        ),
    }
    emit_session(&app, &app_support_dir, session.id);
    if let Some(window) = app.get_webview_window(CAPTION_WINDOW_LABEL) {
        let _ = window.hide();
    }
    finish_recorder_capture(&app, generation);
    streaming_session::release_whisper_busy(&app.state::<AppState>().whisper_busy);
}

/// Tell the user while they are still recording, not only after Stop.
#[cfg(target_os = "macos")]
fn report_once(app: &tauri::AppHandle, id: i64, slot: &mut Option<String>, message: String) {
    if slot.is_none() {
        emit_error(app, Some(id), message.clone());
    }
    *slot = Some(message);
}

#[cfg(target_os = "macos")]
fn live_decode_error_is_reported(kind: streaming_session::WindowResultKind) -> bool {
    kind == streaming_session::WindowResultKind::Committed
}

/// Save every captured sample. The live decoder is only a preview: when it
/// falls behind or dies, it loses its 16 kHz copy and the quality pass rebuilds
/// that text from the saved audio.
#[cfg(target_os = "macos")]
fn record_audio(
    samples_rx: Receiver<PooledMicrophoneSamples>,
    writer: &mut RecorderAudioWriter,
    mut resampler: BandlimitedChunkResampler,
    asr_tx: SyncSender<CapturedAudioChunk>,
) -> Result<()> {
    let mut lost_chunks = 0_u64;
    let mut forward = |chunk: CapturedAudioChunk| {
        if !chunk.samples.is_empty() && asr_tx.try_send(chunk).is_err() {
            lost_chunks += 1;
            if lost_chunks == 1 {
                log::warn!(
                    "Recorder live decoder does not keep up; the quality pass will repair the text"
                );
            }
        }
    };
    let mut resampler_error = None;
    for samples in samples_rx {
        writer.append_f32(samples.samples())?;
        if resampler_error.is_none() {
            match resampler.push_f32(samples.samples()) {
                Ok(chunk) => forward(chunk),
                Err(error) => resampler_error = Some(error),
            }
        }
    }
    if resampler_error.is_none() {
        match resampler.finish() {
            Ok(chunk) => forward(chunk),
            Err(error) => resampler_error = Some(error),
        }
    }
    if let Some(error) = resampler_error {
        log::error!("Recorder live preview stopped: {error}");
    }
    if lost_chunks > 0 {
        log::warn!("Recorder live decoder missed {lost_chunks} audio chunks");
    }
    Ok(())
}

#[cfg(target_os = "macos")]
const LIVE_DECODER_STOPPED: &str =
    "Live transcription stopped. The recording continues; its text is rebuilt after Stop.";

#[cfg(target_os = "macos")]
fn decoder_exit_failure(outcome: &std::thread::Result<()>) -> Option<String> {
    outcome.is_err().then(|| LIVE_DECODER_STOPPED.into())
}

#[cfg(target_os = "macos")]
pub(super) fn spawn_recorder_pipeline(
    app: tauri::AppHandle,
    app_support_dir: PathBuf,
    session: RecorderSession,
    generation: u64,
    decoder_model: RecorderDecoderModel,
    samples_rx: Receiver<PooledMicrophoneSamples>,
    mut writer: RecorderAudioWriter,
) -> std::sync::mpsc::Sender<String> {
    let timeline_start_ms = writer.duration_ms();
    let (asr_tx, asr_rx) = sync_channel(LIVE_ASR_QUEUE_CAPACITY);
    let (results_tx, results_rx) = streaming_session::result_channel();
    let (tail_persisted_tx, tail_persisted_rx) = std::sync::mpsc::channel();
    let (audio_finalized_tx, audio_finalized_rx) = std::sync::mpsc::channel();
    let (terminal_failure_tx, terminal_failure_rx) = std::sync::mpsc::channel();
    let (decoder_finished_tx, decoder_finished_rx) = std::sync::mpsc::channel();
    let sample_rate = session.sample_rate;
    let quality_model = decoder_model.clone();

    std::thread::spawn(move || {
        let resampler = match BandlimitedChunkResampler::new(sample_rate, crate::audio::SAMPLE_RATE)
        {
            Ok(value) => value,
            Err(error) => {
                let _ = audio_finalized_tx.send(Err(AppError::Audio(error.to_string())));
                return;
            }
        };
        let finalized = record_audio(samples_rx, &mut writer, resampler, asr_tx).and_then(|()| {
            tail_persisted_rx.recv().map_err(|_| {
                AppError::Store("Recorder transcript finalizer disconnected".into())
            })?;
            writer.finalize()
        });
        let _ = audio_finalized_tx.send(finalized);
    });

    std::thread::spawn(move || {
        let outcome =
            std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| match decoder_model {
                RecorderDecoderModel::Whisper(ctx) => streaming_session::run_windowed_decode_from(
                    move || streaming_session::WhisperSessionDecoder::new(&ctx),
                    asr_rx,
                    results_tx,
                    0,
                    timeline_start_ms,
                ),
                RecorderDecoderModel::GigaAm(model) => streaming_session::run_windowed_decode_from(
                    move || Ok(streaming_session::GigaAmSessionDecoder::new(model)),
                    asr_rx,
                    results_tx,
                    0,
                    timeline_start_ms,
                ),
                RecorderDecoderModel::QwenGguf(model) => {
                    streaming_session::run_windowed_decode_from(
                        move || Ok(streaming_session::QwenGgufSessionDecoder::new(model)),
                        asr_rx,
                        results_tx,
                        0,
                        timeline_start_ms,
                    )
                }
            }));
        let failure = decoder_exit_failure(&outcome);
        let _ = decoder_finished_tx.send(failure);
    });

    std::thread::spawn(move || {
        drive_recorder_results(
            app,
            app_support_dir,
            session,
            generation,
            results_rx,
            RecorderFinalizationChannels {
                tail_persisted_tx,
                audio_finalized_rx,
                decoder_finished_rx,
                terminal_failure_rx,
            },
            quality_model,
        )
    });
    terminal_failure_tx
}

#[cfg(target_os = "macos")]
#[derive(Clone)]
pub(super) enum RecorderDecoderModel {
    Whisper(std::sync::Arc<whisper_rs::WhisperContext>),
    QwenGguf(std::sync::Arc<crate::qwen_gguf_asr::QwenGgufAsrModel>),
    GigaAm(std::sync::Arc<crate::gigaam_asr::GigaAmModel>),
}

#[cfg(target_os = "macos")]
#[tauri::command]
pub(crate) async fn start_recorder_session(
    app: tauri::AppHandle,
    state: State<'_, AppState>,
    draft_id: Option<RecorderSessionId>,
) -> Result<RecorderSessionDto> {
    start_recorder_impl(app, &state, draft_id).await
}

#[cfg(target_os = "macos")]
#[tauri::command]
pub(crate) async fn stop_recorder_session(
    app: tauri::AppHandle,
    state: State<'_, AppState>,
) -> Result<()> {
    stop_recorder_impl(app, &state).await
}

#[cfg(not(target_os = "macos"))]
#[tauri::command]
pub(crate) async fn start_recorder_session(
    _state: State<'_, AppState>,
    _draft_id: Option<RecorderSessionId>,
) -> Result<RecorderSessionDto> {
    Err(AppError::Capture(
        "Recorder microphone capture is only available on macOS".into(),
    ))
}

#[cfg(not(target_os = "macos"))]
#[tauri::command]
pub(crate) async fn stop_recorder_session(_state: State<'_, AppState>) -> Result<()> {
    Err(AppError::Capture(
        "Recorder microphone capture is only available on macOS".into(),
    ))
}

#[cfg(all(test, target_os = "macos"))]
#[path = "recorder/tests.rs"]
mod tests;
