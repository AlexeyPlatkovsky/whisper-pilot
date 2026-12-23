//! Start and Stop of a Recorder capture.

use super::super::live_capture;
use super::integration::{emit_error, emit_session};
use super::pipeline::{self, LiveRecording};
use super::{open_dto, RecorderSessionDto};
use crate::asr::{self, AsrMode};
use crate::error::{AppError, Result};
use crate::live_capture::{LiveCapturePhase, LiveCaptureSource};
use crate::microphone_audio::{
    MicrophoneCaptureFailure, MicrophoneCaptureSession, PooledMicrophoneSamples,
    CAPTURE_QUEUE_CAPACITY,
};
use crate::model_claim::ModelUser;
use crate::recorder_audio::RecorderAudioWriter;
use crate::recorder_store::{
    NewRecorderSession, RecorderSession, RecorderSessionId, RecorderStatus, RecorderStore,
};
use crate::speech_model;
use crate::state::{app_data_dir, now_ms, AppState};
use crate::transcribe::UNDETECTED_LANGUAGE;
use std::sync::mpsc::{sync_channel, Receiver};

/// What the recording was before this start, and becomes again if it fails.
#[derive(Clone, Copy, PartialEq)]
enum Origin {
    New,
    Draft,
    Completed,
}

struct OpenedMicrophone {
    writer: RecorderAudioWriter,
    samples: Receiver<PooledMicrophoneSamples>,
    failures: Receiver<MicrophoneCaptureFailure>,
}

/// Starts a new recording, a draft, or the continuation of a completed one.
pub(crate) async fn start_recorder_impl(
    app: tauri::AppHandle,
    state: &AppState,
    requested_id: Option<RecorderSessionId>,
) -> Result<RecorderSessionDto> {
    let app_support_dir = app_data_dir(&app)?;
    let claim = state.model_claims.claim(ModelUser::Recorder)?;
    let store = RecorderStore::open_runtime(&app_support_dir)?;
    let requested = requested_id
        .map(|id| startable_session(&store, id))
        .transpose()?;
    let origin = match &requested {
        None => Origin::New,
        Some(session) if session.is_draft => Origin::Draft,
        Some(_) => Origin::Completed,
    };
    let spec = match &requested {
        Some(session) => asr::resolve_selection(&session.asr_model_id, AsrMode::Recorder)?,
        None => speech_model::selected_spec(&app_support_dir, AsrMode::Recorder)?,
    };
    let microphone = MicrophoneCaptureSession::probe_default_input()?;
    if let Some(recorded) = requested.as_ref().filter(|_| origin == Origin::Completed) {
        if microphone.sample_rate != recorded.sample_rate {
            return Err(AppError::Capture(format!(
                "the selected microphone uses {} Hz, but this recording uses {} Hz; select the original input device or create a new recording",
                microphone.sample_rate, recorded.sample_rate
            )));
        }
    }
    let model = state.speech_model(app_support_dir.clone(), spec).await?;

    let session = match requested {
        Some(draft) if draft.is_draft => store.activate_draft(draft.id, microphone.sample_rate),
        Some(recorded) => store.resume_session(recorded.id),
        None => {
            let now = now_ms()?;
            store.create_session(NewRecorderSession {
                title: format!("Recording {now}"),
                created_at_ms: now,
                sample_rate: microphone.sample_rate,
                asr_model_id: spec.model_id.to_string(),
                asr_engine: spec.engine.as_str().to_string(),
                asr_language: UNDETECTED_LANGUAGE.to_string(),
            })
        }
    }?;
    let generation = live_capture::begin(&app, session.id, LiveCaptureSource::Recorder)
        .map_err(|error| undo_start(&store, session.id, origin, error))?;
    let opened = match open_microphone(&app, &session, origin, generation).await {
        Ok(opened) => opened,
        Err(error) => {
            let error = undo_start(&store, session.id, origin, error);
            live_capture::abandon_start(&app, generation, &error);
            if origin != Origin::New {
                // A view may have read the recording in the state of the start.
                emit_session(&app, &app_support_dir, session.id);
            }
            return Err(error);
        }
    };
    if origin == Origin::Completed {
        // On screen it would hide what is said now. The quality pass after Stop
        // deletes it as well.
        if let Err(error) = store.delete_polished(session.id) {
            log::warn!(
                "Recorder {}: the old polished text stays: {error}",
                session.id
            );
        }
    }

    let recording = LiveRecording {
        app: app.clone(),
        app_support_dir: app_support_dir.clone(),
        session: session.clone(),
        generation,
    };
    let failure_tx = pipeline::spawn(recording, model, claim, opened.samples, opened.writer);
    let monitor_app = app.clone();
    std::thread::spawn(move || {
        if let Ok(failure) = opened.failures.recv() {
            let _ = failure_tx.send(failure.message.clone());
            emit_error(&monitor_app, Some(session.id), &failure.message);
            live_capture::fail(&monitor_app, generation, &failure.message);
        }
    });
    emit_session(&app, &app_support_dir, session.id);
    open_dto(&app_support_dir, session.id)
}

fn startable_session(store: &RecorderStore, id: RecorderSessionId) -> Result<RecorderSession> {
    store
        .get_session(id)?
        .filter(|session| session.is_draft || session.status == RecorderStatus::Completed)
        .ok_or_else(|| {
            AppError::Store(format!(
                "Recorder session {id} is not ready to start or continue"
            ))
        })
}

async fn open_microphone(
    app: &tauri::AppHandle,
    session: &RecorderSession,
    origin: Origin,
    generation: u64,
) -> Result<OpenedMicrophone> {
    let (path, sample_rate) = (session.audio_path.clone(), session.sample_rate);
    let writer = tokio::task::spawn_blocking(move || {
        if origin == Origin::Completed {
            RecorderAudioWriter::resume(&path, sample_rate)
        } else {
            RecorderAudioWriter::create(&path, sample_rate)
        }
    })
    .await
    .map_err(|error| AppError::Audio(format!("Recorder audio setup failed: {error}")))??;
    let (samples_tx, samples) = sync_channel(CAPTURE_QUEUE_CAPACITY);
    let started = MicrophoneCaptureSession::start(samples_tx)?;
    if started.info.sample_rate != sample_rate {
        return Err(AppError::Capture(
            "default microphone format changed during Recorder startup; retry".into(),
        ));
    }
    live_capture::install(app, generation, started.session, session.duration_ms)?;
    Ok(OpenedMicrophone {
        writer,
        samples,
        failures: started.failures,
    })
}

/// Returns the error to show: `error`, and what could not be undone.
fn undo_start(
    store: &RecorderStore,
    id: RecorderSessionId,
    origin: Origin,
    error: AppError,
) -> AppError {
    let undone = match origin {
        Origin::New => store.discard_failed_start(id),
        Origin::Draft => store.restore_draft_after_failed_start(id),
        Origin::Completed => store.restore_completed_after_failed_resume(id),
    };
    match undone {
        Ok(()) => error,
        Err(undo) => AppError::Capture(format!(
            "{error}; Recorder startup rollback also failed: {undo}"
        )),
    }
}

/// Ends the audio; the pipeline saves what is left and completes the session.
pub(crate) async fn stop_recorder_impl(app: tauri::AppHandle, state: &AppState) -> Result<()> {
    let snapshot = state.live_capture().snapshot();
    let is_capturing = matches!(
        snapshot.phase,
        LiveCapturePhase::Starting | LiveCapturePhase::Capturing
    );
    let Some(id) = snapshot
        .session_id
        .filter(|_| is_capturing && snapshot.source == Some(LiveCaptureSource::Recorder))
    else {
        return Err(AppError::Capture(
            "Recorder is not currently capturing".into(),
        ));
    };
    let microphone = live_capture::stop(&app, LiveCaptureSource::Recorder)?;
    // A start that is still running has none. It undoes the session itself, so
    // that must not be shown as finalizing.
    if microphone.is_some() {
        let app_support_dir = app_data_dir(&app)?;
        RecorderStore::open_runtime(&app_support_dir)?.mark_finalizing(id)?;
        emit_session(&app, &app_support_dir, id);
    }
    Ok(())
}
