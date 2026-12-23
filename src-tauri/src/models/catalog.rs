//! The static model catalog and its path/download-state resolution: the
//! trusted list of models and assets, on-disk path construction, per-target
//! asset resolution, listing, and deletion.

use crate::asr::{spec_by_id as asr_spec_by_id, AsrEngine, AsrMode};
use crate::error::{AppError, Result};
use serde::Serialize;
use std::path::{Path, PathBuf};

/// One downloadable file of a catalog entry.
#[derive(Debug, PartialEq)]
pub struct ModelAsset {
    pub url: &'static str,
    pub sha256: &'static str,
    pub size_bytes: u64,
    pub file_name: &'static str,
}

/// One row in the AI models section: a task and the files it needs.
#[derive(Debug, PartialEq)]
pub struct ModelCatalogEntry {
    pub id: &'static str,
    pub task: &'static str,
    pub label: &'static str,
    pub recommended: bool,
    pub assets: &'static [ModelAsset],
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum LlmProfile {
    Fast,
    Quality,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct LlmModelSpec {
    pub model_id: &'static str,
    pub profile: LlmProfile,
    pub recommended: bool,
    pub context_tokens: u32,
    pub temperature: f32,
    pub top_p: f32,
    pub top_k: i32,
    pub min_memory_gb: u16,
    pub thinking_policy: &'static str,
    pub chat_template: &'static str,
    pub template_family: &'static str,
    pub license: &'static str,
}

pub const LLM_SPECS: &[LlmModelSpec] = &[
    LlmModelSpec {
        model_id: "qwen3.5-4b-q4km",
        profile: LlmProfile::Fast,
        recommended: true,
        context_tokens: 16_384,
        temperature: 0.2,
        top_p: 0.9,
        top_k: 20,
        min_memory_gb: 12,
        thinking_policy: "disabled-and-stripped",
        chat_template: "chatml",
        template_family: "qwen",
        license: "Apache-2.0",
    },
    LlmModelSpec {
        model_id: "qwen3.8-9b-q6k",
        profile: LlmProfile::Quality,
        recommended: false,
        context_tokens: 16_384,
        temperature: 0.6,
        top_p: 0.95,
        top_k: 20,
        min_memory_gb: 24,
        thinking_policy: "strip-leading-think",
        chat_template: "chatml",
        template_family: "qwen",
        license: "Apache-2.0",
    },
    LlmModelSpec {
        model_id: "gemma4-12b-q4",
        profile: LlmProfile::Quality,
        recommended: false,
        context_tokens: 16_384,
        temperature: 0.2,
        top_p: 0.9,
        top_k: 20,
        min_memory_gb: 24,
        thinking_policy: "disabled-and-stripped",
        chat_template: "gemma4-canonical-no-think",
        template_family: "gemma",
        license: "Gemma Terms",
    },
];

pub fn llm_spec_by_id(id: &str) -> Option<&'static LlmModelSpec> {
    LLM_SPECS.iter().find(|spec| spec.model_id == id)
}

pub fn llm_spec_by_file_name(file_name: &str) -> Option<&'static LlmModelSpec> {
    let entry = CATALOG.iter().find(|entry| {
        entry.task == "llm"
            && entry
                .assets
                .iter()
                .any(|asset| asset.file_name == file_name)
    })?;
    llm_spec_by_id(entry.id)
}

/// Every URL, SHA-256 and size was checked against the publishing source.
pub const CATALOG: &[ModelCatalogEntry] = &[
    ModelCatalogEntry {
        id: "transcription",
        task: "transcription",
        label: "Whisper large-v3-turbo (Q8)",
        recommended: false,
        assets: &[ModelAsset {
            url: "https://huggingface.co/ggerganov/whisper.cpp/resolve/main/ggml-large-v3-turbo-q8_0.bin",
            sha256: "317eb69c11673c9de1e1f0d459b253999804ec71ac4c23c17ecf5fbe24e259a1",
            size_bytes: 874_188_075,
            file_name: "ggml-large-v3-turbo-q8_0.bin",
        }],
    },
    // The files speakrs reads together, at the revision that 0.8.1 names;
    // CC-BY-4.0, credited in the README.
    ModelCatalogEntry {
        id: "pyannote-wespeaker",
        task: "diarization",
        label: "Pyannote 3.0 + WeSpeaker",
        recommended: true,
        assets: &[
            ModelAsset {
                url: "https://huggingface.co/avencera/speakrs-models/resolve/67f963b6a1d94fcd4678948237b3cc8bd69bf1d8/segmentation-3.0.safetensors",
                sha256: "88e7883cf56f679170e162419efddf970f929915281ebce80e351c42b5a7115d",
                size_bytes: 5_897_576,
                file_name: "pyannote-wespeaker/segmentation-3.0.safetensors",
            },
            ModelAsset {
                url: "https://huggingface.co/avencera/speakrs-models/resolve/67f963b6a1d94fcd4678948237b3cc8bd69bf1d8/wespeaker-multimask-tail.safetensors",
                sha256: "b97b090ceebcf10924732ad4552a2d867d76d38dcc1409a13687a6ba71ff1ef3",
                size_bytes: 26_527_656,
                file_name: "pyannote-wespeaker/wespeaker-multimask-tail.safetensors",
            },
            ModelAsset {
                url: "https://huggingface.co/avencera/speakrs-models/resolve/67f963b6a1d94fcd4678948237b3cc8bd69bf1d8/wespeaker-voxceleb-resnet34.min_num_samples.txt",
                sha256: "e4df891c484d7abb985dadf539fa1883a646dab6337af5cae4159c587b7050cc",
                size_bytes: 4,
                file_name: "pyannote-wespeaker/wespeaker-voxceleb-resnet34.min_num_samples.txt",
            },
            ModelAsset {
                url: "https://huggingface.co/avencera/speakrs-models/resolve/67f963b6a1d94fcd4678948237b3cc8bd69bf1d8/plda_lda.npy",
                sha256: "e20c9b012bebd1aabda5a38a127e63a43cf35debdc502715fc143e2fb6bc3c4b",
                size_bytes: 131_200,
                file_name: "pyannote-wespeaker/plda_lda.npy",
            },
            ModelAsset {
                url: "https://huggingface.co/avencera/speakrs-models/resolve/67f963b6a1d94fcd4678948237b3cc8bd69bf1d8/plda_tr.npy",
                sha256: "e700b68cb319de3fafb5fa093eb9222c23c447084741f8d3a533640d425510ee",
                size_bytes: 131_200,
                file_name: "pyannote-wespeaker/plda_tr.npy",
            },
            ModelAsset {
                url: "https://huggingface.co/avencera/speakrs-models/resolve/67f963b6a1d94fcd4678948237b3cc8bd69bf1d8/plda_mu.npy",
                sha256: "d286d48acf99bbc1ed1502fed0a3e361ae5626ce1870c8be9f7397c5e47886c6",
                size_bytes: 1_152,
                file_name: "pyannote-wespeaker/plda_mu.npy",
            },
            ModelAsset {
                url: "https://huggingface.co/avencera/speakrs-models/resolve/67f963b6a1d94fcd4678948237b3cc8bd69bf1d8/plda_psi.npy",
                sha256: "d7128c9ed2f28a9781971805131129f077c04f948e2df12e52dcdb99f2b4e5f5",
                size_bytes: 1_152,
                file_name: "pyannote-wespeaker/plda_psi.npy",
            },
            ModelAsset {
                url: "https://huggingface.co/avencera/speakrs-models/resolve/67f963b6a1d94fcd4678948237b3cc8bd69bf1d8/plda_mean1.npy",
                sha256: "e424c0c352182aa8e0f555dec1f3b30e29a20b9ed6b25d339f112af92e51e36f",
                size_bytes: 2_176,
                file_name: "pyannote-wespeaker/plda_mean1.npy",
            },
            ModelAsset {
                url: "https://huggingface.co/avencera/speakrs-models/resolve/67f963b6a1d94fcd4678948237b3cc8bd69bf1d8/plda_mean2.npy",
                sha256: "6f6fb708a2037197b5b84ffeaa8f140cb878088fbecd6ab042ad26a7691bd2cf",
                size_bytes: 640,
                file_name: "pyannote-wespeaker/plda_mean2.npy",
            },
        ],
    },
    ModelCatalogEntry {
        id: "qwen3-asr-1.7b-q8_0",
        task: "transcription",
        label: "Qwen3-ASR 1.7B (Q8_0)",
        recommended: false,
        assets: &[
            ModelAsset {
                url: "https://huggingface.co/ggml-org/Qwen3-ASR-1.7B-GGUF/resolve/36a678687ba7d07a74ca70ccb0e36902e005fb80/Qwen3-ASR-1.7B-Q8_0.gguf",
                sha256: "58e22d0532d4eacaf034cfac17a6fed159f37c41390c710186783be439d1fc57",
                size_bytes: 2_165_034_944,
                file_name: "qwen3-asr-1.7b/Qwen3-ASR-1.7B-Q8_0.gguf",
            },
            ModelAsset {
                url: "https://huggingface.co/ggml-org/Qwen3-ASR-1.7B-GGUF/resolve/36a678687ba7d07a74ca70ccb0e36902e005fb80/mmproj-Qwen3-ASR-1.7B-Q8_0.gguf",
                sha256: "46c1d533af3f354ceb37ce855dbceff7da7fa7cf1e6a523df3b13440bd164c0d",
                size_bytes: 355_709_344,
                file_name: "qwen3-asr-1.7b/mmproj-Qwen3-ASR-1.7B-Q8_0.gguf",
            },
        ],
    },
    ModelCatalogEntry {
        id: "gigaam-v4-ru-en-int8",
        task: "transcription",
        label: "GigaAM v4 (Russian and English)",
        recommended: true,
        assets: &[
            ModelAsset {
                url: "https://huggingface.co/csukuangfj/sherpa-onnx-nemo-transducer-punct-giga-am-v4-ru-en-2026-11-28/resolve/963201ca6ea635f0c37efa8b1d1ab62f9b47cdb1/encoder.int8.onnx",
                sha256: "fb46dc31e87e4984dae9a2505dceb2cb9bf7b45dc12992dd09425dc0a773ce9d",
                size_bytes: 240_077_125,
                file_name: "gigaam-v4/encoder.int8.onnx",
            },
            ModelAsset {
                url: "https://huggingface.co/csukuangfj/sherpa-onnx-nemo-transducer-punct-giga-am-v4-ru-en-2026-11-28/resolve/963201ca6ea635f0c37efa8b1d1ab62f9b47cdb1/decoder.onnx",
                sha256: "af4b2b18119edd8886f7f1707e425fdf6d33b04fecee10694946c097b75073d2",
                size_bytes: 4_600_143,
                file_name: "gigaam-v4/decoder.onnx",
            },
            ModelAsset {
                url: "https://huggingface.co/csukuangfj/sherpa-onnx-nemo-transducer-punct-giga-am-v4-ru-en-2026-11-28/resolve/963201ca6ea635f0c37efa8b1d1ab62f9b47cdb1/joiner.onnx",
                sha256: "5dd00da87105cefba92ee239a04d6e1fdb8b22c3e8240223aa435da732828aee",
                size_bytes: 2_712_927,
                file_name: "gigaam-v4/joiner.onnx",
            },
            ModelAsset {
                url: "https://huggingface.co/csukuangfj/sherpa-onnx-nemo-transducer-punct-giga-am-v4-ru-en-2026-11-28/resolve/963201ca6ea635f0c37efa8b1d1ab62f9b47cdb1/tokens.txt",
                sha256: "4af4f59269ff664ea6a55838b12fa0cb5e07bd5e019202b4d38b3fbc9275e923",
                size_bytes: 9_982,
                file_name: "gigaam-v4/tokens.txt",
            },
        ],
    },
    ModelCatalogEntry {
        id: "qwen3.5-4b-q4km",
        task: "llm",
        label: "Qwen3.5 4B (Q4_K_M) · Fast",
        recommended: true,
        assets: &[ModelAsset {
            url: "https://huggingface.co/unsloth/Qwen3.5-4B-GGUF/resolve/e87f176479d0855a907a41277aca2f8ee7a09523/Qwen3.5-4B-Q4_K_M.gguf",
            sha256: "00fe7986ff5f6b463e62455821146049db6f9313603938a70800d1fb69ef11a4",
            size_bytes: 2_740_937_888,
            file_name: "Qwen3.5-4B-Q4_K_M.gguf",
        }],
    },
    ModelCatalogEntry {
        id: "qwen3.8-9b-q6k",
        task: "llm",
        label: "Qwen3.8 9B (Q6_K) · Quality",
        recommended: false,
        assets: &[ModelAsset {
            url: "https://huggingface.co/empero-ai/Qwen3.8-9B-Distill-GGUF/resolve/760121cd70bb4c36b2b5ec58eb765e0df5987efe/Qwen3.8-9B-Q6_K.gguf",
            sha256: "0f1271373f899912bfe4ea76299af7dd83722d98ea421b0827501c3a2c6da22b",
            size_bytes: 7_558_901_056,
            file_name: "Qwen3.8-9B-Q6_K.gguf",
        }],
    },
    ModelCatalogEntry {
        id: "gemma4-12b-q4",
        task: "llm",
        label: "Gemma 4 12B QAT (Q4_0) · Quality",
        recommended: false,
        assets: &[ModelAsset {
            url: "https://huggingface.co/google/gemma-4-12B-it-qat-q4_0-gguf/resolve/29d097773436b69ff9feafd636ab4cf873786537/gemma-4-12b-it-qat-q4_0.gguf",
            sha256: "93567e57a8fe10b23569b9d9ec38cd005deedf71e29477c421a4b83f418a538b",
            size_bytes: 6_975_879_296,
            file_name: "gemma-4-12b-it-qat-q4_0.gguf",
        }],
    },
];

/// One catalog entry as the frontend sees it.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct TaskModel {
    pub id: String,
    pub task: String,
    pub label: String,
    pub downloaded: bool,
    pub size_bytes: u64,
    pub recommended: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub profile: Option<LlmProfile>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub min_memory_gb: Option<u16>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub license: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub engine: Option<AsrEngine>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub compatible_modes: Option<Vec<AsrMode>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub supports_timestamps: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub supports_language_detection: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub supports_mixed_language: Option<bool>,
}

pub(crate) fn models_dir(app_support_dir: &Path) -> PathBuf {
    app_support_dir.join("models")
}

pub(crate) fn asset_path(app_support_dir: &Path, asset: &ModelAsset) -> PathBuf {
    models_dir(app_support_dir).join(asset.file_name)
}

pub(crate) fn is_asset_downloaded(app_support_dir: &Path, asset: &ModelAsset) -> bool {
    std::fs::metadata(asset_path(app_support_dir, asset))
        .map(|m| m.len() == asset.size_bytes)
        .unwrap_or(false)
}

pub(crate) fn entry_downloaded(app_support_dir: &Path, entry: &ModelCatalogEntry) -> bool {
    entry
        .assets
        .iter()
        .all(|a| is_asset_downloaded(app_support_dir, a))
}

pub(crate) fn find_entry(id: &str) -> Option<&'static ModelCatalogEntry> {
    CATALOG.iter().find(|entry| entry.id == id)
}

/// Whether every file of the entry is on disk in its full size.
pub(crate) fn is_downloaded(app_support_dir: &Path, id: &str) -> bool {
    find_entry(id).is_some_and(|entry| entry_downloaded(app_support_dir, entry))
}

/// List every catalog entry with its current downloaded state.
pub fn list_task_models(app_support_dir: &Path) -> Vec<TaskModel> {
    CATALOG
        .iter()
        .map(|entry| {
            let llm = llm_spec_by_id(entry.id);
            let asr = asr_spec_by_id(entry.id);
            TaskModel {
                id: entry.id.to_string(),
                task: entry.task.to_string(),
                label: entry.label.to_string(),
                downloaded: entry_downloaded(app_support_dir, entry),
                size_bytes: entry.assets.iter().map(|asset| asset.size_bytes).sum(),
                recommended: entry.recommended,
                profile: llm.map(|spec| spec.profile),
                min_memory_gb: llm
                    .map(|spec| spec.min_memory_gb)
                    .or(asr.map(|spec| spec.min_memory_gb)),
                license: llm
                    .map(|spec| spec.license)
                    .or(asr.map(|spec| spec.license))
                    .map(str::to_string),
                engine: asr.map(|spec| spec.engine),
                compatible_modes: asr.map(|spec| spec.compatible_modes.to_vec()),
                supports_timestamps: asr.map(|spec| spec.capabilities.timestamps),
                supports_language_detection: asr.map(|spec| spec.capabilities.language_detection),
                supports_mixed_language: asr.map(|spec| spec.capabilities.mixed_language),
            }
        })
        .collect()
}

/// Delete the files of catalog entry `id`. A file that is already missing is
/// not an error; an unknown id is.
pub fn delete_model(app_support_dir: &Path, id: &str) -> Result<()> {
    let entry = find_entry(id).ok_or_else(|| AppError::ModelCatalogNotFound(id.to_string()))?;
    for asset in entry.assets {
        match std::fs::remove_file(asset_path(app_support_dir, asset)) {
            Err(error) if error.kind() != std::io::ErrorKind::NotFound => return Err(error.into()),
            _ => {}
        }
    }
    Ok(())
}

/// Path to the first file of catalog entry `id`, if the id is known.
pub fn primary_asset_path(app_support_dir: &Path, id: &str) -> Option<PathBuf> {
    let asset = find_entry(id)?.assets.first()?;
    Some(asset_path(app_support_dir, asset))
}

/// The paths of all files of catalog entry `id`, in catalog order.
pub fn asset_paths(app_support_dir: &Path, id: &str) -> Option<Vec<PathBuf>> {
    let assets = find_entry(id)?.assets.iter();
    Some(
        assets
            .map(|asset| asset_path(app_support_dir, asset))
            .collect(),
    )
}
