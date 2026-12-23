//! Native file-dialog IPC commands: pick a source file and save exported text.

use crate::error::{AppError, Result};

/// Open a native file picker for audio/video and return the chosen path.
#[tauri::command]
pub(crate) async fn open_file_dialog(extensions: Vec<String>) -> Option<String> {
    tokio::task::spawn_blocking(move || {
        rfd::FileDialog::new()
            .add_filter("Audio/Video", &extensions)
            .add_filter("All files", &["*"])
            .pick_file()
            .map(|p| p.to_string_lossy().to_string())
    })
    .await
    .ok()
    .flatten()
}

/// Save `content` to a user-chosen destination; return the path written.
#[tauri::command]
pub(crate) async fn save_text_dialog(
    content: String,
    default_name: Option<String>,
) -> Result<Option<String>> {
    let name = default_name.unwrap_or_else(|| "transcript.txt".to_string());
    let picked = tokio::task::spawn_blocking(move || {
        let extension = std::path::Path::new(&name)
            .extension()
            .map_or("txt".into(), |extension| extension.to_string_lossy());
        rfd::FileDialog::new()
            .set_file_name(&name)
            .add_filter("Transcript", &[extension])
            .save_file()
    })
    .await
    .map_err(|e| AppError::Io(e.to_string()))?;

    let Some(dest) = picked else {
        return Ok(None);
    };
    std::fs::write(&dest, content)?;
    Ok(Some(dest.to_string_lossy().to_string()))
}
