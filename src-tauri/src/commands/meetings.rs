//! Meeting-library IPC commands: create/list/open/rename/delete meetings and
//! auto-save transcript segment and MFU edits.

use crate::error::Result;
use crate::meetings::{MeetingDto, MeetingSummaryDto, SegmentDto};
use crate::state::{app_data_dir, now_ms};
use crate::store::MeetingMfu;

/// Create and return an empty persisted meeting. Attaching a file and starting
/// transcription are separate, explicit actions.
#[tauri::command]
pub(crate) fn create_meeting(app: tauri::AppHandle) -> Result<MeetingDto> {
    crate::meetings::create_empty_meeting(&app_data_dir(&app)?, now_ms()?)
}

/// List persisted meetings newest first for the library sidebar.
#[tauri::command]
pub(crate) fn list_meetings(app: tauri::AppHandle) -> Result<Vec<MeetingSummaryDto>> {
    crate::meetings::list_meetings(&app_data_dir(&app)?)
}

/// Open a complete persisted meeting for the active workspace.
#[tauri::command]
pub(crate) fn open_meeting(app: tauri::AppHandle, id: i64) -> Result<MeetingDto> {
    crate::meetings::open_meeting(&app_data_dir(&app)?, id)
}

#[tauri::command]
pub(crate) fn rename_meeting(app: tauri::AppHandle, id: i64, title: String) -> Result<MeetingDto> {
    crate::meetings::rename_meeting(&app_data_dir(&app)?, id, title)
}

#[tauri::command]
pub(crate) fn delete_meeting(app: tauri::AppHandle, id: i64) -> Result<()> {
    crate::meetings::delete_meeting(&app_data_dir(&app)?, id)
}

#[tauri::command]
pub(crate) fn clear_meeting(app: tauri::AppHandle, id: i64) -> Result<MeetingDto> {
    crate::meetings::clear_meeting(&app_data_dir(&app)?, id)
}

/// Auto-save a single transcript segment's edited text. `index` addresses the
/// meeting's currently displayed (speaker-coalesced) segment list, matching
/// what the workspace renders — see `meetings::update_segment`.
#[tauri::command]
pub(crate) fn update_segment(
    app: tauri::AppHandle,
    id: i64,
    index: usize,
    text: String,
) -> Result<MeetingDto> {
    crate::meetings::update_segment(&app_data_dir(&app)?, id, index, text)
}

/// The transcript in the pieces it was decoded in, for subtitles.
#[tauri::command]
pub(crate) fn list_transcript_phrases(app: tauri::AppHandle, id: i64) -> Result<Vec<SegmentDto>> {
    crate::meetings::list_transcript_phrases(&app_data_dir(&app)?, id)
}

/// Name a speaker of the current transcript.
#[tauri::command]
pub(crate) fn name_speaker(
    app: tauri::AppHandle,
    id: i64,
    speaker_id: i64,
    name: String,
) -> Result<MeetingDto> {
    crate::meetings::name_speaker(&app_data_dir(&app)?, id, speaker_id, &name)
}

/// Auto-save the meeting MFU fields as the user edits them.
#[tauri::command]
pub(crate) fn update_mfu(app: tauri::AppHandle, mfu: MeetingMfu) -> Result<MeetingDto> {
    crate::meetings::update_mfu(&app_data_dir(&app)?, mfu)
}

/// The ids of the items of `library`, in any mode, whose text contains `query`.
#[tauri::command(async)]
pub(crate) fn search_library(
    app: tauri::AppHandle,
    library: crate::library_search::Library,
    query: String,
) -> Result<Vec<i64>> {
    crate::library_search::find_items(&app_data_dir(&app)?, library, &query)
}
