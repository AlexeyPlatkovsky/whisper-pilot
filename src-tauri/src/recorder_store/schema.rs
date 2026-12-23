//! The Recorder tables, and what brings those of an older version up to date.

use crate::db::add_column;
use crate::error::Result;
use rusqlite::Connection;

const SCHEMA: &str = r#"
CREATE TABLE IF NOT EXISTS recorder_sessions (
    id              INTEGER PRIMARY KEY AUTOINCREMENT,
    title           TEXT NOT NULL,
    created_at_ms   INTEGER NOT NULL,
    updated_at_ms   INTEGER NOT NULL,
    sample_rate     INTEGER NOT NULL CHECK (sample_rate > 0),
    duration_ms     INTEGER NOT NULL DEFAULT 0,
    status          TEXT NOT NULL CHECK (status IN ('recording', 'finalizing', 'completed', 'recoverable', 'delete_failed')),
    audio_path      TEXT NOT NULL,
    recovery_reason TEXT,
    asr_model_id   TEXT NOT NULL DEFAULT 'transcription',
    asr_engine     TEXT NOT NULL DEFAULT 'whisper',
    asr_language   TEXT NOT NULL DEFAULT 'auto',
    is_draft       INTEGER NOT NULL DEFAULT 0 CHECK (is_draft IN (0, 1)),
    -- First sample whose text still comes from the live decode; NULL when the
    -- whole transcript is final.
    refine_from_sample INTEGER
);
CREATE TABLE IF NOT EXISTS recorder_segments (
    id           INTEGER PRIMARY KEY AUTOINCREMENT,
    session_id   INTEGER NOT NULL REFERENCES recorder_sessions(id) ON DELETE CASCADE,
    start_sample INTEGER NOT NULL CHECK (start_sample >= 0),
    end_sample   INTEGER NOT NULL CHECK (end_sample >= start_sample),
    text         TEXT NOT NULL,
    language     TEXT NOT NULL
);
CREATE INDEX IF NOT EXISTS idx_recorder_segments_session_start
    ON recorder_segments(session_id, start_sample, id);
CREATE TABLE IF NOT EXISTS recorder_polished (
    session_id INTEGER PRIMARY KEY REFERENCES recorder_sessions(id) ON DELETE CASCADE,
    text       TEXT NOT NULL
);
-- Kept independently of recorder_sessions so a committed deletion can finish
-- removing same-volume quarantine files after a crash or process termination.
CREATE TABLE IF NOT EXISTS recorder_cleanup_tombstones (
    quarantine_path TEXT PRIMARY KEY
);
"#;

pub(crate) fn migrate(connection: &Connection) -> Result<()> {
    connection.execute_batch(SCHEMA)?;
    for (column, definition) in [
        ("asr_model_id", "TEXT NOT NULL DEFAULT 'transcription'"),
        ("asr_engine", "TEXT NOT NULL DEFAULT 'whisper'"),
        ("asr_language", "TEXT NOT NULL DEFAULT 'auto'"),
        (
            "is_draft",
            "INTEGER NOT NULL DEFAULT 0 CHECK (is_draft IN (0, 1))",
        ),
        ("refine_from_sample", "INTEGER"),
    ] {
        add_column(connection, "recorder_sessions", column, definition)?;
    }
    Ok(())
}
