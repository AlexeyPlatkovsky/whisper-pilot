//! Engine- and capability-aware ASR selection. This is the single source of
//! truth for which engine may serve each application mode; callers never
//! infer capabilities from catalog order or asset shape.

use crate::error::{AppError, Result};
use serde::{Deserialize, Serialize};

pub const DEFAULT_ASR_MODEL_ID: &str = "transcription";
pub const QWEN3_ASR_17_GGUF_MODEL_ID: &str = "qwen3-asr-1.7b-q8_0";
pub const GIGAAM_V4_MODEL_ID: &str = "gigaam-v4-ru-en-int8";

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AsrEngine {
    Whisper,
    Qwen3Asr,
    #[serde(rename = "gigaam")]
    GigaAm,
}

impl AsrEngine {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Whisper => "whisper",
            Self::Qwen3Asr => "qwen3_asr",
            Self::GigaAm => "gigaam",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AsrMode {
    Meeting,
    Streaming,
    Recorder,
}

impl AsrMode {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Meeting => "Meeting",
            Self::Streaming => "Streaming",
            Self::Recorder => "Recorder",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub struct AsrCapabilities {
    pub offline: bool,
    pub streaming: bool,
    pub timestamps: bool,
    pub language_detection: bool,
    pub mixed_language: bool,
}

#[derive(Debug, Clone, Copy)]
pub struct AsrModelSpec {
    pub model_id: &'static str,
    pub engine: AsrEngine,
    pub capabilities: AsrCapabilities,
    pub compatible_modes: &'static [AsrMode],
    pub min_memory_gb: u16,
    pub license: &'static str,
}

const ALL_MODES: &[AsrMode] = &[AsrMode::Meeting, AsrMode::Streaming, AsrMode::Recorder];

pub const ASR_SPECS: &[AsrModelSpec] = &[
    AsrModelSpec {
        model_id: DEFAULT_ASR_MODEL_ID,
        engine: AsrEngine::Whisper,
        capabilities: AsrCapabilities {
            offline: true,
            streaming: true,
            timestamps: true,
            language_detection: true,
            mixed_language: true,
        },
        compatible_modes: ALL_MODES,
        min_memory_gb: 8,
        license: "MIT",
    },
    AsrModelSpec {
        model_id: QWEN3_ASR_17_GGUF_MODEL_ID,
        engine: AsrEngine::Qwen3Asr,
        capabilities: AsrCapabilities {
            offline: true,
            streaming: true,
            timestamps: false,
            language_detection: true,
            mixed_language: true,
        },
        compatible_modes: ALL_MODES,
        min_memory_gb: 8,
        license: "Apache-2.0",
    },
    AsrModelSpec {
        model_id: GIGAAM_V4_MODEL_ID,
        engine: AsrEngine::GigaAm,
        capabilities: AsrCapabilities {
            offline: true,
            streaming: true,
            timestamps: false,
            // Russian and English only, with no language input or output.
            language_detection: false,
            mixed_language: true,
        },
        compatible_modes: ALL_MODES,
        min_memory_gb: 8,
        license: "MIT",
    },
];

pub fn spec_by_id(model_id: &str) -> Option<&'static AsrModelSpec> {
    ASR_SPECS.iter().find(|spec| spec.model_id == model_id)
}

pub fn resolve_selection(model_id: &str, mode: AsrMode) -> Result<&'static AsrModelSpec> {
    let spec = spec_by_id(model_id)
        .ok_or_else(|| AppError::InvalidSetting(format!("unknown ASR model id: {model_id}")))?;
    if !spec.compatible_modes.contains(&mode) {
        return Err(AppError::InvalidSetting(format!(
            "{} is not available for {}; select Whisper instead",
            model_id,
            mode.as_str()
        )));
    }
    Ok(spec)
}
