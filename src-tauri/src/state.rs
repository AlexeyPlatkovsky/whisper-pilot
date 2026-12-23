//! Tauri app state: shared model runtimes and the single live audio source.

use crate::asr::AsrModelSpec;
use crate::error::{AppError, Result};
use crate::live_capture::LiveCaptureCoordinator;
use crate::llm;
use crate::model_claim::ModelClaims;
use crate::speech_model::SpeechModel;
use std::path::PathBuf;
use std::sync::{Arc, Mutex as StdMutex, MutexGuard, PoisonError};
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

#[derive(Default)]
pub(crate) struct AppState {
    speech_model: Mutex<Option<(&'static str, SpeechModel)>>,
    pub(crate) model_claims: ModelClaims,
    /// One bounded local-LLM scheduler and selected-model cache for the app.
    /// App ownership ensures Metal resources are released during teardown.
    pub(crate) llm_runtime: Arc<llm::LlmRuntime>,
    live_capture: StdMutex<LiveCaptureCoordinator<LiveRuntime>>,
    #[cfg(target_os = "macos")]
    pub(crate) recorder_shortcut_gate: StdMutex<crate::recorder_shortcut::RecorderShortcutGate>,
    #[cfg(target_os = "macos")]
    pub(crate) registered_recorder_shortcut:
        StdMutex<Option<tauri_plugin_global_shortcut::Shortcut>>,
    #[cfg(target_os = "macos")]
    pub(crate) recorder_shortcut_error: StdMutex<Option<String>>,
}

/// The running audio capture. Dropping it ends the audio, and with it the
/// decoder and the worker that saves the text.
pub(crate) type LiveRuntime = Box<dyn Send>;

impl AppState {
    pub(crate) fn live_capture(&self) -> MutexGuard<'_, LiveCaptureCoordinator<LiveRuntime>> {
        self.live_capture
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
    }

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
