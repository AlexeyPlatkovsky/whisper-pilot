//! AI model-management IPC commands: list the catalog, download (SHA-verified,
//! with progress), and delete downloaded model files.

use crate::error::{AppError, Result};
use crate::model_claim::ModelUser;
use crate::models;
use crate::models::TaskModel;
use crate::settings;
use crate::state::{app_data_dir, AppState};
use tauri::Emitter;

/// List the AI models catalog (transcription, diarization) with each
/// entry's current downloaded state.
#[tauri::command]
pub(crate) fn list_task_models(app: tauri::AppHandle) -> Result<Vec<TaskModel>> {
    let dir = app_data_dir(&app)?;
    Ok(models::list_task_models(&dir))
}

/// Download the catalog entry `id`, verifying SHA-256 before marking it
/// ready. Emits `model_download_progress { id, fraction, stage }` as bytes
/// arrive and again when the fetched bytes move on to hash verification.
/// `models_changed` tells every screen about the outcome: the one that asked
/// may be closed by then.
#[tauri::command]
pub(crate) async fn download_model(app: tauri::AppHandle, id: String) -> Result<()> {
    let result = download_and_select(&app, &id).await;
    announce_models(&app, &id, result.as_ref().err());
    result
}

async fn download_and_select(app: &tauri::AppHandle, id: &str) -> Result<()> {
    let dir = app_data_dir(app)?;
    let progress_app = app.clone();
    let progress_id = id.to_string();
    models::download_model(&dir, id, move |fraction, stage| {
        let _ = progress_app.emit(
            "model_download_progress",
            serde_json::json!({ "id": progress_id, "fraction": fraction, "stage": stage }),
        );
    })
    .await?;
    select_first_llm(&dir, id)
}

/// The first language model is the one to use; later ones wait to be chosen.
fn select_first_llm(dir: &std::path::Path, id: &str) -> Result<()> {
    if is_llm(id) && settings::get_settings(dir).active_model_llm.is_none() {
        settings::set_setting(dir, "active_model.llm", id)?;
    }
    Ok(())
}

fn is_llm(id: &str) -> bool {
    models::CATALOG
        .iter()
        .any(|entry| entry.id == id && entry.task == "llm")
}

fn announce_models(app: &tauri::AppHandle, id: &str, error: Option<&AppError>) {
    let error = error.map(ToString::to_string);
    let _ = app.emit(
        "models_changed",
        serde_json::json!({ "id": id, "error": error }),
    );
}

/// Delete catalog entry `id`'s downloaded file(s), returning it to
/// not-downloaded. Deleting the active speaker model also turns the speaker
/// detection off, so that a later transcription does not warn about it.
#[tauri::command]
pub(crate) async fn delete_model(
    app: tauri::AppHandle,
    state: tauri::State<'_, AppState>,
    id: String,
) -> Result<()> {
    let dir = app_data_dir(&app)?;
    if is_llm(&id) {
        let runtime = std::sync::Arc::clone(&state.llm_runtime);
        return tokio::task::spawn_blocking(move || {
            runtime.mutate_selected_model(|| delete_llm_model_under_barrier(&dir, &id))
        })
        .await
        .map_err(|error| AppError::Llm(error.to_string()))?;
    }

    let is_asr = crate::asr::spec_by_id(&id).is_some();
    let _claim = is_asr
        .then(|| state.model_claims.claim(ModelUser::Settings))
        .transpose()?;

    delete_and_deselect(&dir, &id)?;
    // A deleted model must not stay usable until the next launch.
    if is_asr {
        state.unload_speech_model().await;
    }
    Ok(())
}

/// Takes the selection back first: a model of several files can lose some of
/// them before the deletion fails, and is not usable then.
fn delete_and_deselect(dir: &std::path::Path, id: &str) -> Result<()> {
    let settings = settings::get_settings(dir);
    if settings.active_model_transcription.as_deref() == Some(id) {
        let fallback = crate::asr::DEFAULT_ASR_MODEL_ID;
        settings::set_setting(dir, "active_model.transcription", fallback)?;
    }
    if settings.active_model_diarization == id {
        settings::set_setting(dir, "active_model.diarization", "none")?;
    }
    models::delete_model(dir, id)
}

/// Called only while the application's selected-model mutation barrier is
/// held. Clear an active selection before deleting its file, and restore that
/// selection if deletion fails, so persistence never points at an asset this
/// operation removed.
fn delete_llm_model_under_barrier(dir: &std::path::Path, id: &str) -> Result<()> {
    let was_active = settings::get_settings(dir).active_model_llm.as_deref() == Some(id);
    if was_active {
        settings::set_setting(dir, "active_model.llm", "")?;
    }

    if let Err(delete_error) = models::delete_model(dir, id) {
        if was_active {
            if let Err(rollback_error) = settings::set_setting(dir, "active_model.llm", id) {
                return Err(AppError::Io(format!(
                    "model deletion failed ({delete_error}); restoring the active model selection also failed ({rollback_error})"
                )));
            }
        }
        return Err(delete_error);
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn first_llm_id() -> &'static str {
        models::CATALOG
            .iter()
            .find(|entry| entry.task == "llm")
            .expect("LLM catalog entry")
            .id
    }

    #[test]
    fn only_the_first_downloaded_llm_selects_itself() {
        let temp = tempfile::tempdir().expect("temp dir");
        let selected = || settings::get_settings(temp.path()).active_model_llm;

        select_first_llm(temp.path(), crate::asr::DEFAULT_ASR_MODEL_ID).unwrap();
        assert_eq!(selected(), None);
        select_first_llm(temp.path(), first_llm_id()).unwrap();
        assert_eq!(selected().as_deref(), Some(first_llm_id()));
        let second = models::CATALOG
            .iter()
            .rfind(|entry| entry.task == "llm")
            .expect("another LLM");
        assert_ne!(second.id, first_llm_id());
        select_first_llm(temp.path(), second.id).unwrap();
        assert_eq!(selected().as_deref(), Some(first_llm_id()));
    }

    #[test]
    fn failed_active_llm_deletion_restores_the_persisted_selection() {
        let temp = tempfile::tempdir().expect("temp dir");
        let id = first_llm_id();
        settings::set_setting(temp.path(), "active_model.llm", id).expect("select model");
        let asset_path = models::asset_paths(temp.path(), id)
            .expect("known model")
            .remove(0);
        std::fs::create_dir_all(&asset_path).expect("make deletion fail on a directory");

        delete_llm_model_under_barrier(temp.path(), id)
            .expect_err("remove_file must reject a directory");

        assert_eq!(
            settings::get_settings(temp.path())
                .active_model_llm
                .as_deref(),
            Some(id)
        );
    }

    #[test]
    fn successful_active_llm_deletion_clears_the_persisted_selection_first() {
        let temp = tempfile::tempdir().expect("temp dir");
        let id = first_llm_id();
        settings::set_setting(temp.path(), "active_model.llm", id).expect("select model");
        let asset_path = models::asset_paths(temp.path(), id)
            .expect("known model")
            .remove(0);
        std::fs::create_dir_all(asset_path.parent().expect("model parent"))
            .expect("create model dir");
        std::fs::write(&asset_path, b"downloaded model placeholder").expect("write model");

        delete_llm_model_under_barrier(temp.path(), id).expect("delete active model");

        assert!(!asset_path.exists());
        assert_eq!(settings::get_settings(temp.path()).active_model_llm, None);
    }

    /// Loses the first file; the second one cannot be removed.
    fn fail_halfway(dir: &std::path::Path, id: &str) {
        let paths = models::asset_paths(dir, id).expect("known model");
        std::fs::create_dir_all(&paths[1]).expect("make the second deletion fail");
        std::fs::write(&paths[0], b"placeholder").expect("write the first file");

        delete_and_deselect(dir, id).expect_err("a directory is not removed");

        assert!(!paths[0].exists(), "the first file is gone already");
    }

    #[test]
    fn a_half_deleted_model_is_not_selected_any_more() {
        let temp = tempfile::tempdir().expect("temp dir");
        let speech = crate::asr::QWEN3_ASR_17_GGUF_MODEL_ID;
        let speakers = crate::diarize::DIARIZATION_MODEL_ID;
        settings::set_setting(temp.path(), "active_model.transcription", speech).unwrap();
        settings::set_setting(temp.path(), "active_model.diarization", speakers).unwrap();

        fail_halfway(temp.path(), speech);
        fail_halfway(temp.path(), speakers);

        let current = settings::get_settings(temp.path());
        assert_eq!(
            current.active_model_transcription.as_deref(),
            Some(crate::asr::DEFAULT_ASR_MODEL_ID)
        );
        assert!(!current.finds_speakers());
    }

    #[test]
    fn deleting_a_model_leaves_the_selection_of_others_alone() {
        let temp = tempfile::tempdir().expect("temp dir");
        let speakers = crate::diarize::DIARIZATION_MODEL_ID;
        settings::set_setting(temp.path(), "active_model.diarization", speakers).unwrap();

        delete_and_deselect(temp.path(), crate::asr::QWEN3_ASR_17_GGUF_MODEL_ID).unwrap();

        assert!(settings::get_settings(temp.path()).finds_speakers());
    }
}
