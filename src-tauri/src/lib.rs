//! WhisperPilot core: offline file transcription (language auto-detected) with
//! a summary to come.

pub mod asr;
pub mod audio;
pub mod bubble_window;
mod commands;
mod db;
pub mod diarize;
pub mod diarize_process;
pub mod error;
mod events;
pub mod gigaam_asr;
mod library_search;
pub mod live_capture;
pub mod llm;
pub mod meetings;
pub mod microphone_audio;
pub mod microphone_permission;
mod model_claim;
pub mod models;
mod native_logs;
#[cfg(target_os = "macos")]
pub mod qwen_gguf_asr;
pub mod recorder_audio;
pub mod recorder_shortcut;
pub mod recorder_store;
mod recording_windows;
pub mod settings;
mod speech_model;
mod state;
pub mod store;
pub mod streaming;
pub mod streaming_audio;
pub mod streaming_session;
pub mod streaming_store;
pub mod transcribe;

pub use commands::transcription::TranscribeMeetingResult;

use state::AppState;

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    // This same binary is re-executed as a diarization worker (WP-53). That
    // launch must be recognized before anything else starts: it builds no
    // window and touches no Tauri state.
    if let Some(code) = diarize_process::worker_exit_code() {
        std::process::exit(code);
    }

    env_logger::Builder::from_env(env_logger::Env::default().default_filter_or("info")).init();

    let builder = tauri::Builder::default().manage(AppState::default());
    #[cfg(target_os = "macos")]
    let builder = builder.plugin(
        tauri_plugin_global_shortcut::Builder::new()
            .with_handler(|app, shortcut, event| {
                commands::recorder::handle_global_shortcut(app, shortcut, event)
            })
            .build(),
    );
    builder
        .setup(|app| {
            commands::streaming::streaming_library::reconcile_interrupted_meetings(app.handle());
            #[cfg(target_os = "macos")]
            {
                if let Err(error) = commands::menu::setup(app.handle()) {
                    // The buttons on the screen do the same.
                    log::error!("The menu bar has no app commands: {error}");
                }
                if let Err(error) = commands::recorder::setup_recorder(app) {
                    // Transcription and Meeting work without it; opening
                    // Recorder shows the storage error itself.
                    log::error!("Recorder is unavailable: {error}");
                }
                if let Err(error) = commands::bubble::setup_bubble(app) {
                    // The bubble is an optional recovery surface. A failure to
                    // create it must leave the primary application usable;
                    // collapse attempts will return a visible error instead.
                    log::error!("Recorder bubble is unavailable: {error}");
                }
            }
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            commands::dialogs::open_file_dialog,
            commands::bubble::collapse_to_bubble,
            commands::bubble::restore_main_from_bubble,
            commands::bubble::set_bubble_always_on_top,
            commands::meetings::create_meeting,
            commands::meetings::list_meetings,
            commands::meetings::open_meeting,
            commands::meetings::rename_meeting,
            commands::meetings::delete_meeting,
            commands::meetings::clear_meeting,
            commands::meetings::update_segment,
            commands::meetings::update_mfu,
            commands::meetings::name_speaker,
            commands::meetings::list_transcript_phrases,
            commands::meetings::search_library,
            commands::transcription::set_meeting_source,
            commands::transcription::transcribe_meeting,
            commands::transcription::diarize_meeting,
            commands::streaming::streaming_library::list_streaming_sessions,
            commands::streaming::streaming_library::open_streaming_session,
            commands::streaming::streaming_library::rename_streaming_session,
            commands::streaming::streaming_library::delete_streaming_session,
            commands::streaming::streaming_library::clear_streaming_session,
            commands::streaming::streaming_library::update_streaming_window,
            commands::streaming::streaming_library::update_streaming_mfu,
            commands::streaming::streaming_library::list_streaming_translations,
            commands::streaming::streaming_library::create_streaming_session,
            commands::streaming::start_streaming_session,
            commands::streaming::stop_streaming_session,
            commands::live_capture::get_live_capture_snapshot,
            commands::recorder::library::get_microphone_permission_status,
            commands::recorder::library::request_microphone_permission,
            commands::recorder::library::show_recorder_workspace,
            commands::recorder::library::list_recorder_sessions,
            commands::recorder::library::open_recorder_session,
            commands::recorder::library::create_recorder_draft,
            commands::recorder::library::rename_recorder_session,
            commands::recorder::library::delete_recorder_session,
            commands::recorder::library::clear_recorder_recording,
            commands::recorder::library::update_recorder_segment,
            commands::recorder::library::recover_recorder_session,
            commands::recorder::library::export_recorder_wav,
            commands::recorder::start_recorder_session,
            commands::recorder::stop_recorder_session,
            commands::streaming::streaming_library::set_streaming_translation_enabled,
            commands::streaming::streaming_library::set_streaming_translation_target_language,
            commands::dialogs::save_text_dialog,
            commands::settings::get_settings,
            commands::settings::set_setting,
            commands::settings::set_recorder_shortcut,
            commands::settings::get_recorder_shortcut_status,
            commands::models::list_task_models,
            commands::models::download_model,
            commands::models::delete_model,
            commands::mfu::generate_mfu,
            commands::mfu::generate_streaming_mfu,
            commands::mfu::generate_streaming_prettify,
            commands::mfu::accept_streaming_prettify,
            commands::mfu::revert_streaming_prettify,
            commands::mfu::generate_recorder_polish,
            commands::mfu::accept_recorder_polish,
            commands::mfu::revert_recorder_polish,
            commands::mfu::translate_streaming_window
        ])
        .run(tauri::generate_context!())
        .expect("error while running WhisperPilot");
}
