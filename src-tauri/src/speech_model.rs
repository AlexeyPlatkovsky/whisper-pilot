//! A loaded speech model, whichever engine runs it.

use crate::asr::{self, AsrEngine, AsrMode, AsrModelSpec};
use crate::error::{AppError, Result};
use crate::gigaam_asr::GigaAmModel;
use crate::llm::SharedLlamaBackend;
use crate::models::{asset_paths, catalog::entry_downloaded, CATALOG};
#[cfg(target_os = "macos")]
use crate::qwen_gguf_asr::QwenGgufAsrModel;
#[cfg(target_os = "macos")]
use crate::streaming_session::{SessionDecoder, WhisperSessionDecoder};
use crate::transcribe::{self, Transcription};
use std::path::Path;
use std::sync::Arc;
use whisper_rs::WhisperContext;

/// The model that the user chose in Settings.
pub(crate) fn selected_spec(
    app_support_dir: &Path,
    mode: AsrMode,
) -> Result<&'static AsrModelSpec> {
    let selected = crate::settings::get_settings(app_support_dir).active_model_transcription;
    let id = selected.as_deref().unwrap_or(asr::DEFAULT_ASR_MODEL_ID);
    asr::resolve_selection(id, mode)
}

#[derive(Clone)]
pub(crate) enum SpeechModel {
    Whisper(Arc<WhisperContext>),
    GigaAm(Arc<GigaAmModel>),
    #[cfg(target_os = "macos")]
    Qwen(Arc<QwenGgufAsrModel>),
}

impl SpeechModel {
    /// Reads up to several GB, so it belongs on a blocking thread.
    pub(crate) fn load(
        app_support_dir: &Path,
        spec: &AsrModelSpec,
        llama: Arc<SharedLlamaBackend>,
    ) -> Result<Self> {
        if spec.engine == AsrEngine::Whisper {
            // It can also come from WHISPERPILOT_MODEL_PATH.
            let context = transcribe::load_model(app_support_dir)?;
            return Ok(Self::Whisper(Arc::new(context)));
        }
        if !CATALOG
            .iter()
            .any(|entry| entry.id == spec.model_id && entry_downloaded(app_support_dir, entry))
        {
            return Err(AppError::ModelNotFound(spec.model_id.into()));
        }
        let paths = asset_paths(app_support_dir, spec.model_id).unwrap_or_default();
        #[cfg(target_os = "macos")]
        if spec.engine == AsrEngine::Qwen3Asr {
            let model = QwenGgufAsrModel::load(&paths, llama)?;
            return Ok(Self::Qwen(Arc::new(model)));
        }
        #[cfg(not(target_os = "macos"))]
        if spec.engine == AsrEngine::Qwen3Asr {
            drop(llama);
            return Err(AppError::InvalidSetting(
                "Qwen3-ASR is only available on macOS".into(),
            ));
        }
        Ok(Self::GigaAm(Arc::new(GigaAmModel::load(&paths)?)))
    }

    pub(crate) fn transcribe_recording(
        &self,
        samples: &[f32],
        on_progress: impl FnMut(i32) + Send,
    ) -> Result<Transcription> {
        match self {
            Self::Whisper(context) => transcribe::transcribe(context, samples, on_progress),
            Self::GigaAm(model) => model.transcribe_recording(samples, on_progress),
            #[cfg(target_os = "macos")]
            Self::Qwen(model) => model.transcribe_recording(samples, on_progress),
        }
    }

    /// The decoder of one live session.
    #[cfg(target_os = "macos")]
    pub(crate) fn session_decoder(&self) -> Result<Box<dyn SessionDecoder>> {
        Ok(match self {
            Self::Whisper(context) => Box::new(WhisperSessionDecoder::new(context)?),
            Self::GigaAm(model) => Box::new(Arc::clone(model)),
            Self::Qwen(model) => Box::new(Arc::clone(model)),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::asr::{ASR_SPECS, DEFAULT_ASR_MODEL_ID};

    #[test]
    fn a_model_without_all_its_files_is_not_loaded() {
        let dir = tempfile::tempdir().unwrap();
        for spec in ASR_SPECS
            .iter()
            .filter(|spec| spec.model_id != DEFAULT_ASR_MODEL_ID)
        {
            let result = SpeechModel::load(dir.path(), spec, Default::default());

            let message = result.err().expect("no files are installed").to_string();
            assert!(message.contains(spec.model_id), "{message}");
            assert!(message.contains("Settings"), "{message}");
        }
    }
}
