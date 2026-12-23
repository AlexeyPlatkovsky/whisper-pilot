//! What the Meeting store reads from its rows.

use super::*;
use rusqlite::Row;

pub(super) fn session_by_id(
    connection: &Connection,
    id: StreamingSessionId,
) -> Result<Option<StreamingSessionRecord>> {
    db::row(
        connection,
        "SELECT id, title, created_at_ms, updated_at_ms, status, translation_enabled,
                translation_target_language
         FROM streaming_sessions WHERE id = ?1",
        params![id],
        session_from_row,
    )
}

pub(super) fn session_from_row(row: &Row<'_>) -> rusqlite::Result<StreamingSessionRecord> {
    Ok(StreamingSessionRecord {
        id: row.get(0)?,
        title: row.get(1)?,
        created_at_ms: row.get(2)?,
        updated_at_ms: row.get(3)?,
        status: row.get(4)?,
        translation_enabled: row.get(5)?,
        translation_target_language: row.get(6)?,
    })
}

pub(super) fn summary_from_row(row: &Row<'_>) -> rusqlite::Result<StreamingSessionSummary> {
    Ok(StreamingSessionSummary {
        id: row.get(0)?,
        title: row.get(1)?,
        created_at_ms: row.get(2)?,
        updated_at_ms: row.get(3)?,
        duration_ms: row.get(7)?,
        status: row.get(4)?,
        translation_enabled: row.get(5)?,
        translation_target_language: row.get(6)?,
    })
}

pub(super) fn mfu_from_row(row: &Row<'_>) -> rusqlite::Result<StreamingMfu> {
    Ok(StreamingMfu {
        session_id: row.get(0)?,
        summary: row.get(1)?,
        decisions: row.get(2)?,
        action_items: row.get(3)?,
        open_questions: row.get(4)?,
        participants: row.get(5)?,
    })
}

pub(super) fn window_from_row(row: &Row<'_>) -> rusqlite::Result<StoredStreamingWindow> {
    Ok(StoredStreamingWindow {
        session_id: row.get(0)?,
        window_index: row.get(1)?,
        start_ms: row.get(2)?,
        end_ms: row.get(3)?,
        text: row.get(4)?,
        language: row.get(5)?,
        outcome_ok: row.get(6)?,
    })
}

pub(super) fn translation_from_row(row: &Row<'_>) -> rusqlite::Result<StreamingTranslation> {
    Ok(StreamingTranslation {
        session_id: row.get(0)?,
        window_index: row.get(1)?,
        target_language: row.get(2)?,
        source_text: row.get(3)?,
        translated_text: row.get(4)?,
        updated_at_ms: row.get(5)?,
    })
}
