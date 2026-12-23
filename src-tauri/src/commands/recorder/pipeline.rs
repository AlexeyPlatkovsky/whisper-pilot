//! The workers of a running Recorder capture: one saves the audio, one decodes
//! it live, one saves the text and completes the session after Stop.

use super::super::live_capture::{self, OnPanic};
use super::integration::{emit_error, emit_session};
use super::{quality_pass, CAPTION_WINDOW_LABEL};
use crate::error::{AppError, Result};
use crate::events::RecorderPartialEvent;
use crate::microphone_audio::{
    BandlimitedChunkResampler, PooledMicrophoneSamples, RESAMPLER_INPUT_CHUNK_FRAMES,
};
use crate::model_claim::ModelClaim;
use crate::recorder_audio::{ms_to_samples, RecorderAudioWriter};
use crate::recorder_store::{NewRecorderSegment, RecorderSession, RecorderStore};
use crate::speech_model::SpeechModel;
use crate::streaming_audio::CapturedAudioChunk;
use crate::streaming_session;
use std::path::PathBuf;
use std::sync::mpsc::{sync_channel, Receiver, SyncSender};
use tauri::{Emitter, Manager};

/// A minute of 48 kHz audio, like Meeting: the live decoder may need seconds
/// for one window and must not lose the audio that arrives meanwhile.
pub(super) const LIVE_ASR_QUEUE_CAPACITY: usize = 60 * 48_000 / RESAMPLER_INPUT_CHUNK_FRAMES + 1;

pub(super) struct LiveRecording {
    pub app: tauri::AppHandle,
    pub app_support_dir: PathBuf,
    pub session: RecorderSession,
    pub generation: u64,
}

struct RecorderFinalizationChannels {
    tail_persisted_tx: std::sync::mpsc::Sender<()>,
    audio_finalized_rx: Receiver<Result<PathBuf>>,
    decoder_finished_rx: Receiver<Option<String>>,
    terminal_failure_rx: Receiver<String>,
}

fn drive_recorder_results(
    recording: LiveRecording,
    results_rx: streaming_session::ResultReceiver,
    finalization: RecorderFinalizationChannels,
    quality_model: SpeechModel,
    claim: ModelClaim,
) {
    let LiveRecording {
        app,
        app_support_dir,
        session,
        generation,
    } = recording;
    let _guard = OnPanic(|| {
        let message = "Recorder stopped because of an internal error; the audio is saved.";
        if let Ok(store) = RecorderStore::open_runtime(&app_support_dir) {
            let _ = store.mark_recoverable(session.id, message);
        }
        emit_error(&app, Some(session.id), message);
        emit_session(&app, &app_support_dir, session.id);
        hide_caption(&app);
        live_capture::fail(&app, generation, message);
    });
    // The first problem of this capture. The quality pass settles it unless the
    // text cannot be rebuilt from the saved audio.
    let mut failure: Option<String> = None;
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
            Ok(transcription) => (transcription.text(), transcription.language),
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
        let segment = NewRecorderSegment {
            start_sample: ms_to_samples(result.start_ms, session.sample_rate),
            end_sample: ms_to_samples(result.end_ms, session.sample_rate),
            text,
            language,
        };
        let saved = store
            .as_ref()
            .ok_or_else(|| AppError::Store("Recorder transcript storage is unavailable".into()))
            .and_then(|store| store.append_segment(session.id, segment));
        match saved {
            Ok(segment) => {
                let _ = app.emit("recorder_segment_committed", segment);
            }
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
    // Storage that failed at the start may work again.
    let store = store.or_else(|| RecorderStore::open_runtime(&app_support_dir).ok());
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
    hide_caption(&app);
    live_capture::finish(&app, generation);
    drop(claim);
}

fn hide_caption(app: &tauri::AppHandle) {
    if let Some(window) = app.get_webview_window(CAPTION_WINDOW_LABEL) {
        let _ = window.hide();
    }
}

/// Tell the user while they are still recording, not only after Stop.
fn report_once(app: &tauri::AppHandle, id: i64, slot: &mut Option<String>, message: String) {
    if slot.is_none() {
        emit_error(app, Some(id), message.clone());
    }
    *slot = Some(message);
}

pub(super) fn live_decode_error_is_reported(kind: streaming_session::WindowResultKind) -> bool {
    kind == streaming_session::WindowResultKind::Committed
}

/// Save every captured sample. The live decoder is only a preview: when it
/// falls behind or dies, it loses its 16 kHz copy and the quality pass rebuilds
/// that text from the saved audio. Returns whether the live text is complete.
pub(super) fn record_audio(
    samples_rx: Receiver<PooledMicrophoneSamples>,
    writer: &mut RecorderAudioWriter,
    mut resampler: BandlimitedChunkResampler,
    asr_tx: SyncSender<CapturedAudioChunk>,
) -> Result<bool> {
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
    let is_complete = resampler_error.is_none() && lost_chunks == 0;
    if let Some(error) = resampler_error {
        log::error!("Recorder live preview stopped: {error}");
    }
    if lost_chunks > 0 {
        log::warn!("Recorder live decoder missed {lost_chunks} audio chunks");
    }
    Ok(is_complete)
}

const LIVE_TEXT_INCOMPLETE: &str =
    "Part of the text is missing and could not be rebuilt from the saved audio.";
const LIVE_DECODER_STOPPED: &str =
    "Live transcription stopped. The recording continues; its text is rebuilt after Stop.";

pub(super) fn decoder_exit_failure(outcome: &std::thread::Result<()>) -> Option<String> {
    outcome.is_err().then(|| LIVE_DECODER_STOPPED.into())
}

/// Returns where to report that the microphone failed.
pub(super) fn spawn(
    recording: LiveRecording,
    model: SpeechModel,
    claim: ModelClaim,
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
    let sample_rate = recording.session.sample_rate;
    let quality_model = model.clone();
    let live_text_failure_tx = terminal_failure_tx.clone();

    std::thread::spawn(move || {
        let resampler = match BandlimitedChunkResampler::new(sample_rate, crate::audio::SAMPLE_RATE)
        {
            Ok(value) => value,
            Err(error) => {
                let _ = audio_finalized_tx.send(Err(AppError::Audio(error.to_string())));
                return;
            }
        };
        let recorded = record_audio(samples_rx, &mut writer, resampler, asr_tx);
        if let Ok(false) = recorded {
            let _ = live_text_failure_tx.send(LIVE_TEXT_INCOMPLETE.into());
        }
        // The finalizer collects failures until every sender is gone.
        drop(live_text_failure_tx);
        let finalized = recorded.and_then(|_| {
            tail_persisted_rx.recv().map_err(|_| {
                AppError::Store("Recorder transcript finalizer disconnected".into())
            })?;
            writer.finalize()
        });
        let _ = audio_finalized_tx.send(finalized);
    });

    std::thread::spawn(move || {
        let outcome = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            streaming_session::run_windowed_decode_from(
                model.session_decoder(),
                asr_rx,
                results_tx,
                0,
                timeline_start_ms,
            )
        }));
        let failure = decoder_exit_failure(&outcome);
        let _ = decoder_finished_tx.send(failure);
    });

    std::thread::spawn(move || {
        drive_recorder_results(
            recording,
            results_rx,
            RecorderFinalizationChannels {
                tail_persisted_tx,
                audio_finalized_rx,
                decoder_finished_rx,
                terminal_failure_rx,
            },
            quality_model,
            claim,
        )
    });
    terminal_failure_tx
}
