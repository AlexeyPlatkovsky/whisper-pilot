//! The steps of a live capture that Meeting and Recorder share. Each of them
//! tells every window about the new state.
#![cfg_attr(not(target_os = "macos"), allow(dead_code))]

use crate::error::{AppError, Result};
use crate::live_capture::{LiveCapturePhase, LiveCaptureSnapshot, LiveCaptureSource};
use crate::state::{AppState, LiveRuntime};
use tauri::{AppHandle, Emitter, Manager, State};

#[tauri::command]
pub(crate) fn get_live_capture_snapshot(state: State<'_, AppState>) -> LiveCaptureSnapshot {
    state.live_capture().snapshot()
}

fn emit(app: &AppHandle, snapshot: LiveCaptureSnapshot) {
    let _ = app.emit("live_capture_state", snapshot);
}

fn cancelled() -> AppError {
    AppError::Capture("the start was cancelled".into())
}

/// Returns the generation that the other steps need. The caller holds the
/// speech model, so nothing else can be capturing.
pub(super) fn begin(app: &AppHandle, session_id: i64, source: LiveCaptureSource) -> Result<u64> {
    let snapshot = app
        .state::<AppState>()
        .live_capture()
        .begin_start(session_id, source)?;
    let generation = snapshot.generation;
    emit(app, snapshot);
    Ok(generation)
}

/// Spares a cancelled start its next slow step.
pub(super) fn ensure_starting(app: &AppHandle, generation: u64) -> Result<()> {
    let snapshot = app.state::<AppState>().live_capture().snapshot();
    if snapshot.generation == generation && snapshot.phase == LiveCapturePhase::Starting {
        Ok(())
    } else {
        Err(cancelled())
    }
}

/// From here on Stop drops `runtime` and with it ends the audio.
pub(super) fn install(
    app: &AppHandle,
    generation: u64,
    runtime: impl Send + 'static,
) -> Result<()> {
    let runtime: LiveRuntime = Box::new(runtime);
    let installed = app
        .state::<AppState>()
        .live_capture()
        .install_runtime(generation, runtime);
    emit(app, installed.map_err(|_late_runtime| cancelled())?);
    Ok(())
}

pub(super) fn abandon_start(app: &AppHandle, generation: u64, error: &AppError) {
    let abandoned = app
        .state::<AppState>()
        .live_capture()
        .abandon_start(generation, error.to_string());
    if let Ok(snapshot) = abandoned {
        emit(app, snapshot);
    }
}

/// Stops a running capture because of an error.
pub(super) fn fail(app: &AppHandle, generation: u64, message: &str) {
    let failed = app
        .state::<AppState>()
        .live_capture()
        .fail(generation, message);
    if let Ok((snapshot, runtime)) = failed {
        emit(app, snapshot);
        drop(runtime);
    }
}

/// Returns the native capture; dropping it ends the audio. A start that is
/// still running has none and ends by itself.
pub(super) fn stop(app: &AppHandle, source: LiveCaptureSource) -> Result<Option<LiveRuntime>> {
    let (snapshot, runtime) = app.state::<AppState>().live_capture().begin_stop(source)?;
    emit(app, snapshot);
    Ok(runtime)
}

pub(super) fn finish(app: &AppHandle, generation: u64) {
    let finished = app
        .state::<AppState>()
        .live_capture()
        .finish_stop(generation);
    if let Ok(snapshot) = finished {
        emit(app, snapshot);
    }
}
