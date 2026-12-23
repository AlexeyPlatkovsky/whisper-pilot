//! The steps of a live capture that Meeting and Recorder share. Each of them
//! tells every window about the new state.
#![cfg_attr(not(target_os = "macos"), allow(dead_code))]

use crate::error::{AppError, Result};
use crate::live_capture::{LiveCapturePhase, LiveCaptureSnapshot, LiveCaptureSource};
use crate::state::{now_ms, AppState, LiveRuntime};
use tauri::{AppHandle, Emitter, Manager, State};

#[tauri::command]
pub(crate) fn get_live_capture_snapshot(state: State<'_, AppState>) -> LiveCaptureSnapshot {
    state.live_capture().snapshot()
}

fn emit(app: &AppHandle, snapshot: LiveCaptureSnapshot) {
    let _ = app.emit("live_capture_state", snapshot);
}

/// `src/liveCaptureState.ts` knows this text: Stop during a start is no error to show.
fn cancelled() -> AppError {
    AppError::Capture("the start was cancelled".into())
}

/// Runs its action when the thread panics while this is alive. A worker that
/// panicked would otherwise leave its capture active until the app restarts.
pub(super) struct OnPanic<F: FnMut()>(pub F);

impl<F: FnMut()> Drop for OnPanic<F> {
    fn drop(&mut self) {
        if std::thread::panicking() {
            (self.0)();
        }
    }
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

/// From here on Stop drops `runtime` and with it ends the audio. `recorded_ms`
/// is what the item had before this capture.
pub(super) fn install(
    app: &AppHandle,
    generation: u64,
    runtime: impl Send + 'static,
    recorded_ms: i64,
) -> Result<()> {
    let runtime: LiveRuntime = Box::new(runtime);
    let started_at_ms = now_ms()? - recorded_ms;
    let installed =
        app.state::<AppState>()
            .live_capture()
            .install_runtime(generation, runtime, started_at_ms);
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

#[cfg(test)]
mod tests {
    use super::{cancelled, OnPanic};
    use std::panic::{catch_unwind, AssertUnwindSafe};

    #[test]
    fn the_ui_knows_the_text_of_a_cancelled_start() {
        let ui = include_str!("../../../src/liveCaptureState.ts");
        let known = ui.split('"').find(|text| text.contains("cancelled"));

        assert!(cancelled().to_string().contains(known.unwrap()));
    }

    #[test]
    fn a_worker_that_panics_ends_its_capture_and_one_that_returns_does_not() {
        let mut ended = 0;
        let outcome = catch_unwind(AssertUnwindSafe(|| {
            let _guard = OnPanic(|| ended += 1);
            panic!("the worker failed");
        }));
        assert!(outcome.is_err());
        assert_eq!(ended, 1);

        drop(OnPanic(|| ended += 1));
        assert_eq!(ended, 1);
    }
}
