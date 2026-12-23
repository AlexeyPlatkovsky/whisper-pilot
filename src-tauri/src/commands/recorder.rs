//! Recorder IPC facade and microphone-capture worker.

#[cfg(target_os = "macos")]
use super::recorder_dto::open_dto;
pub(crate) use super::recorder_dto::{RecorderSessionDto, RecorderSessionSummaryDto};
use crate::error::{AppError, Result};
use crate::live_capture::LiveCaptureSource;
use crate::recorder_store::RecorderSessionId;
use crate::state::AppState;
use tauri::{Manager, State};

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
#[path = "recorder/pipeline.rs"]
mod pipeline;
#[cfg(target_os = "macos")]
#[path = "recorder/quality_pass.rs"]
mod quality_pass;
#[cfg(target_os = "macos")]
pub(crate) use integration::{handle_global_shortcut, setup_recorder};
#[path = "recorder/export.rs"]
mod export;

#[cfg(target_os = "macos")]
pub(super) const CAPTION_WINDOW_LABEL: &str = "recorder-caption";

pub(super) fn ensure_recorder_session_is_not_live(
    app: &tauri::AppHandle,
    id: RecorderSessionId,
) -> Result<()> {
    let snapshot = app.state::<AppState>().live_capture().snapshot();
    if snapshot.is_active()
        && snapshot.source == Some(LiveCaptureSource::Recorder)
        && snapshot.session_id == Some(id)
    {
        return Err(AppError::Store(format!(
            "Recorder session {id} cannot be changed while capture is active"
        )));
    }
    Ok(())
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
