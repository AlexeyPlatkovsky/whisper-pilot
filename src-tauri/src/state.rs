//! Tauri app state: shared model runtimes and the single live audio source.

use crate::asr::AsrModelSpec;
use crate::error::{AppError, Result};
use crate::live_capture::LiveCaptureRuntimeCoordinator;
use crate::llm;
#[cfg(target_os = "macos")]
use crate::microphone_audio;
use crate::speech_model::SpeechModel;
#[cfg(target_os = "macos")]
use crate::streaming_audio;
use std::path::PathBuf;
use std::sync::{Arc, Mutex as StdMutex};
use std::time::{SystemTime, UNIX_EPOCH};
use tauri::Manager;
use tokio::sync::Mutex;

pub(crate) fn app_data_dir(app: &tauri::AppHandle) -> Result<PathBuf> {
    app.path()
        .app_data_dir()
        .map_err(|e| AppError::Io(e.to_string()))
}

pub(crate) fn now_ms() -> Result<i64> {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_err(|error| AppError::Store(error.to_string()))
        .and_then(|duration| {
            i64::try_from(duration.as_millis())
                .map_err(|_| AppError::Store("current time exceeds i64 milliseconds".into()))
        })
}

/// `whisper_busy` enforces WP-71's mutual exclusion (Meeting transcription
/// vs. Streaming session, both contending for `model`'s one cached context)
/// via `streaming_session::WhisperUsageGuard`. It's a plain field, not
/// wrapped alongside `model`, so acquiring it stays synchronous without
/// holding `model`'s lock for the guard's whole lifetime.
#[derive(Default)]
pub(crate) struct AppState {
    speech_model: Mutex<Option<(&'static str, SpeechModel)>>,
    /// Serializes Recorder ASR selection, loading, and deletion. A Start holds
    /// this until its live-capture state is installed, so model deletion cannot
    /// pass an idle check and remove a bundle being loaded by that Start.
    pub(crate) recorder_asr_mutation: Mutex<()>,
    pub(crate) whisper_busy: std::sync::atomic::AtomicU8,
    /// One bounded local-LLM scheduler and selected-model cache for the app.
    /// App ownership ensures Metal resources are released during teardown.
    pub(crate) llm_runtime: Arc<llm::LlmRuntime>,
    /// Authoritative live-capture lifecycle and native runtime. Dropping the
    /// runtime stops system-audio capture and cascades through decode and
    /// persistence. Backend ownership survives navigation and webview
    /// remounts; see `docs/architecture.md`'s Streaming IPC section.
    #[cfg(target_os = "macos")]
    pub(crate) live_capture: StdMutex<LiveCaptureRuntimeCoordinator<LiveCaptureRuntime>>,
    #[cfg(not(target_os = "macos"))]
    pub(crate) live_capture: StdMutex<LiveCaptureRuntimeCoordinator<()>>,
    #[cfg(target_os = "macos")]
    pub(crate) recorder_shortcut_gate: StdMutex<crate::recorder_shortcut::RecorderShortcutGate>,
    #[cfg(target_os = "macos")]
    pub(crate) registered_recorder_shortcut:
        StdMutex<Option<tauri_plugin_global_shortcut::Shortcut>>,
    #[cfg(target_os = "macos")]
    pub(crate) recorder_shortcut_error: StdMutex<Option<String>>,
}

// Both fields are held for their effect, not read back: `session_id`
// documents which session this runtime belongs to (useful reading a debug
// dump or extending this later); `capture`'s only job is to exist until
// `stop_streaming_session` drops it, which is what actually stops capture.
#[cfg(target_os = "macos")]
#[allow(dead_code)]
pub(crate) struct StreamingRuntime {
    pub(crate) session_id: i64,
    pub(crate) capture: streaming_audio::StreamingSession,
}

#[cfg(target_os = "macos")]
#[allow(dead_code)]
pub(crate) struct RecorderRuntime {
    pub(crate) session_id: i64,
    pub(crate) capture: microphone_audio::MicrophoneCaptureSession,
}

#[cfg(target_os = "macos")]
#[allow(dead_code)]
pub(crate) enum LiveCaptureRuntime {
    Streaming(StreamingRuntime),
    Recorder(RecorderRuntime),
}

impl AppState {
    /// The model stays in memory for the next use. Only one does: together the
    /// speech models take several GB.
    pub(crate) async fn speech_model(
        &self,
        app_support_dir: PathBuf,
        spec: &'static AsrModelSpec,
    ) -> Result<SpeechModel> {
        let mut loaded = self.speech_model.lock().await;
        if let Some((id, model)) = loaded.as_ref() {
            if *id == spec.model_id {
                return Ok(model.clone());
            }
        }
        *loaded = None;
        let llama = self.llm_runtime.shared_backend();
        let model =
            tokio::task::spawn_blocking(move || SpeechModel::load(&app_support_dir, spec, llama))
                .await
                .map_err(|error| AppError::ModelLoad(error.to_string()))??;
        *loaded = Some((spec.model_id, model.clone()));
        Ok(model)
    }

    /// Frees the loaded speech model. The caller has made sure that nothing
    /// decodes with it.
    pub(crate) async fn unload_speech_model(&self) {
        *self.speech_model.lock().await = None;
    }
}
