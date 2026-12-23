//! AI model catalog and download: fetch from a known URL, verify SHA-256,
//! and mark ready only on success. A catalog entry may consist of several files.
//!
//! The static catalog and on-disk path/state resolution live in
//! [`catalog`]; the download machinery (fetch, SHA verify, throttled
//! progress) lives in [`download`].

pub(crate) mod catalog;
pub(crate) mod download;

pub(crate) use catalog::is_downloaded;
pub use catalog::{
    asset_paths, delete_model, list_task_models, llm_spec_by_file_name, llm_spec_by_id,
    primary_asset_path, LlmModelSpec, LlmProfile, ModelAsset, ModelCatalogEntry, TaskModel,
    CATALOG, LLM_SPECS,
};
pub use download::{download_model, DownloadStage};

#[cfg(test)]
mod tests {
    use super::*;
    use crate::error::AppError;
    use std::path::Path;

    fn write_sized_placeholder(path: &Path, size_bytes: u64) {
        std::fs::write(path, vec![0u8; size_bytes as usize]).unwrap();
    }

    #[tokio::test]
    async fn list_task_models_reports_shared_transcription_and_diarization_models_not_downloaded_by_default(
    ) {
        let dir = tempfile::tempdir().unwrap();

        let models = list_task_models(dir.path());

        let ids: Vec<&str> = models.iter().map(|m| m.id.as_str()).collect();
        assert!(ids.contains(&"transcription"));
        assert!(ids.contains(&"qwen3-asr-1.7b-q8_0"));
        assert!(ids.contains(&"pyannote-wespeaker"));
        assert!(models.iter().all(|m| !m.downloaded));
    }

    #[test]
    fn qwen_17_catalog_pins_the_backbone_and_audio_projector_and_removes_qwen_25() {
        let qwen = CATALOG
            .iter()
            .find(|entry| entry.id == "qwen3-asr-1.7b-q8_0")
            .expect("Qwen3-ASR 1.7B catalog row");
        assert_eq!(qwen.task, "transcription");
        assert_eq!(qwen.assets.len(), 2);
        assert_eq!(
            qwen.assets[0].file_name,
            "qwen3-asr-1.7b/Qwen3-ASR-1.7B-Q8_0.gguf"
        );
        assert_eq!(qwen.assets[0].size_bytes, 2_165_034_944);
        assert_eq!(
            qwen.assets[0].sha256,
            "58e22d0532d4eacaf034cfac17a6fed159f37c41390c710186783be439d1fc57"
        );
        assert_eq!(
            qwen.assets[1].file_name,
            "qwen3-asr-1.7b/mmproj-Qwen3-ASR-1.7B-Q8_0.gguf"
        );
        assert_eq!(qwen.assets[1].size_bytes, 355_709_344);
        assert_eq!(
            qwen.assets[1].sha256,
            "46c1d533af3f354ceb37ce855dbceff7da7fa7cf1e6a523df3b13440bd164c0d"
        );
        assert!(CATALOG.iter().all(|entry| entry.id != "qwen2.5-3b-q3km"));
        assert!(LLM_SPECS
            .iter()
            .all(|spec| spec.model_id != "qwen2.5-3b-q3km"));
    }

    #[tokio::test]
    async fn qwen_catalog_row_exposes_all_mode_capabilities_and_requires_all_assets() {
        let dir = tempfile::tempdir().unwrap();
        let entry = CATALOG
            .iter()
            .find(|entry| entry.id == "qwen3-asr-1.7b-q8_0")
            .unwrap();
        let paths = asset_paths(dir.path(), entry.id).unwrap();
        for (path, asset) in paths.iter().zip(entry.assets).take(1) {
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            let file = std::fs::File::create(path).unwrap();
            file.set_len(asset.size_bytes).unwrap();
        }
        let partial = list_task_models(dir.path())
            .into_iter()
            .find(|model| model.id == entry.id)
            .unwrap();
        assert!(!partial.downloaded);
        assert_eq!(partial.engine, Some(crate::asr::AsrEngine::Qwen3Asr));
        assert_eq!(
            partial.compatible_modes,
            Some(vec![
                crate::asr::AsrMode::Meeting,
                crate::asr::AsrMode::Streaming,
                crate::asr::AsrMode::Recorder,
            ])
        );
        assert_eq!(partial.supports_timestamps, Some(false));

        let last = entry.assets.last().unwrap();
        let file = std::fs::File::create(paths.last().unwrap()).unwrap();
        file.set_len(last.size_bytes).unwrap();
        assert!(
            list_task_models(dir.path())
                .into_iter()
                .find(|model| model.id == entry.id)
                .unwrap()
                .downloaded
        );
    }

    #[test]
    fn gigaam_v4_row_pins_four_files_and_declares_what_the_engine_can_do() {
        let dir = tempfile::tempdir().unwrap();
        let entry = CATALOG
            .iter()
            .find(|entry| entry.id == "gigaam-v4-ru-en-int8")
            .expect("GigaAM v4 catalog row");
        let files: Vec<&str> = entry.assets.iter().map(|a| a.file_name).collect();
        assert_eq!(
            files,
            [
                "gigaam-v4/encoder.int8.onnx",
                "gigaam-v4/decoder.onnx",
                "gigaam-v4/joiner.onnx",
                "gigaam-v4/tokens.txt",
            ]
        );
        assert!(entry.assets.iter().all(|a| a
            .url
            .contains("/resolve/963201ca6ea635f0c37efa8b1d1ab62f9b47cdb1/")));

        let row = list_task_models(dir.path())
            .into_iter()
            .find(|model| model.id == entry.id)
            .unwrap();
        assert!(!row.downloaded);
        assert_eq!(row.engine, Some(crate::asr::AsrEngine::GigaAm));
        assert_eq!(row.size_bytes, 247_400_177);
        assert_eq!(row.license.as_deref(), Some("MIT"));
        assert_eq!(row.compatible_modes.map(|modes| modes.len()), Some(3));
        assert_eq!(row.supports_timestamps, Some(false));
        assert_eq!(row.supports_language_detection, Some(false));
    }

    #[test]
    fn gigaam_is_the_recommended_transcription_model() {
        let dir = tempfile::tempdir().unwrap();

        let recommended: Vec<_> = list_task_models(dir.path())
            .into_iter()
            .filter(|model| model.task == "transcription" && model.recommended)
            .map(|model| model.id)
            .collect();

        assert_eq!(recommended, ["gigaam-v4-ru-en-int8"]);
    }

    #[tokio::test]
    async fn delete_model_removes_file_and_list_reports_not_downloaded() {
        let dir = tempfile::tempdir().unwrap();
        tokio::fs::create_dir_all(catalog::models_dir(dir.path()))
            .await
            .unwrap();
        let path = catalog::models_dir(dir.path()).join("ggml-large-v3-turbo-q8_0.bin");
        tokio::fs::write(&path, b"placeholder").await.unwrap();

        delete_model(dir.path(), "transcription").unwrap();

        assert!(!path.exists());
        let models = list_task_models(dir.path());
        let transcription = models.iter().find(|m| m.id == "transcription").unwrap();
        assert!(!transcription.downloaded);
    }

    #[tokio::test]
    async fn delete_model_is_idempotent_when_file_already_missing() {
        let dir = tempfile::tempdir().unwrap();

        delete_model(dir.path(), "transcription").unwrap();
    }

    #[tokio::test]
    async fn delete_model_rejects_unknown_id() {
        let dir = tempfile::tempdir().unwrap();

        let err = delete_model(dir.path(), "not-a-real-model").unwrap_err();

        assert!(matches!(err, AppError::ModelCatalogNotFound(_)));
    }

    #[test]
    fn primary_asset_path_resolves_transcription_asset_under_models_dir() {
        let dir = tempfile::tempdir().unwrap();

        let path = primary_asset_path(dir.path(), "transcription").unwrap();

        assert_eq!(
            path,
            dir.path()
                .join("models")
                .join("ggml-large-v3-turbo-q8_0.bin")
        );
    }

    #[test]
    fn primary_asset_path_none_for_unknown_id() {
        let dir = tempfile::tempdir().unwrap();

        assert!(primary_asset_path(dir.path(), "not-a-real-model").is_none());
    }

    #[test]
    fn the_speaker_model_is_ready_with_all_nine_files_in_one_directory() {
        let dir = tempfile::tempdir().unwrap();
        let entry = CATALOG
            .iter()
            .find(|entry| entry.id == crate::diarize::DIARIZATION_MODEL_ID)
            .expect("the speaker model is in the catalog");
        let paths = asset_paths(dir.path(), entry.id).unwrap();
        let home = paths[0].parent().unwrap();
        assert_eq!(entry.task, "diarization");
        assert_eq!(paths.len(), 9);
        assert!(paths.iter().all(|path| path.parent() == Some(home)));
        assert!(entry.assets.iter().all(|asset| asset
            .url
            .contains("/resolve/67f963b6a1d94fcd4678948237b3cc8bd69bf1d8/")));

        std::fs::create_dir_all(home).unwrap();
        for (path, asset) in paths.iter().zip(entry.assets) {
            assert!(!is_downloaded(dir.path(), entry.id));
            write_sized_placeholder(path, asset.size_bytes);
        }
        assert!(is_downloaded(dir.path(), entry.id));

        delete_model(dir.path(), entry.id).unwrap();
        assert!(paths.iter().all(|path| !path.exists()));
    }
}
