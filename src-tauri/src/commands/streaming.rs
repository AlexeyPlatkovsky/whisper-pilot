//! Meeting IPC commands: the library, and Start and Stop of a live Meeting.

use crate::error::Result;
use crate::state::AppState;
use crate::streaming::StreamingSessionSummaryDto;
use crate::streaming_store::StreamingSessionId;
use tauri::State;

#[cfg(target_os = "macos")]
#[path = "streaming_capture.rs"]
mod capture;
#[path = "streaming_library.rs"]
pub(crate) mod streaming_library;

#[cfg(target_os = "macos")]
#[tauri::command]
pub(crate) async fn start_streaming_session(
    app: tauri::AppHandle,
    state: State<'_, AppState>,
    session_id: Option<StreamingSessionId>,
) -> Result<StreamingSessionSummaryDto> {
    capture::start(app, &state, session_id).await
}

#[cfg(target_os = "macos")]
#[tauri::command]
pub(crate) async fn stop_streaming_session(app: tauri::AppHandle) -> Result<()> {
    capture::stop(&app)
}

#[cfg(not(target_os = "macos"))]
fn unavailable<T>() -> Result<T> {
    Err(crate::error::AppError::Capture(
        "Meeting audio capture is only available on macOS".into(),
    ))
}

#[cfg(not(target_os = "macos"))]
#[tauri::command]
pub(crate) async fn start_streaming_session(
    _state: State<'_, AppState>,
    _session_id: Option<StreamingSessionId>,
) -> Result<StreamingSessionSummaryDto> {
    unavailable()
}

#[cfg(not(target_os = "macos"))]
#[tauri::command]
pub(crate) async fn stop_streaming_session() -> Result<()> {
    unavailable()
}
