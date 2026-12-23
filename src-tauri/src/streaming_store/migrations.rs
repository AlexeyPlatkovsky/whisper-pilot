//! The Meeting tables, and what brings those of an older version up to date.

use crate::db::{add_column, column_exists, rename_mfu_table, table_exists};
use crate::error::Result;
use rusqlite::Connection;

pub(crate) fn migrate(connection: &Connection) -> Result<()> {
    rename_mfu_table(
        connection,
        "streaming_notes",
        "streaming_mfu",
        "streaming_sessions",
        "session_id",
    )?;
    // A translation belonged to a paragraph before it belonged to a phrase.
    if column_exists(connection, "streaming_translations", "paragraph_key")? {
        connection.execute_batch(
            "ALTER TABLE streaming_translations RENAME COLUMN paragraph_key TO window_index;",
        )?;
    }
    if table_exists(connection, "streaming_sessions")? {
        add_column(
            connection,
            "streaming_sessions",
            "translation_enabled",
            "INTEGER NOT NULL DEFAULT 0",
        )?;
        add_target_language(connection)?;
    }
    connection.execute_batch(SCHEMA)?;
    // Without a known coverage an MFU never reads as outdated.
    add_column(connection, "streaming_mfu", "covers_until_ms", "INTEGER")?;
    Ok(())
}

/// The language of the latest translation becomes the meeting's own.
fn add_target_language(connection: &Connection) -> Result<()> {
    let is_added = add_column(
        connection,
        "streaming_sessions",
        "translation_target_language",
        "TEXT NOT NULL DEFAULT 'ru' CHECK(translation_target_language IN ('en', 'ru'))",
    )?;
    if is_added && column_exists(connection, "streaming_translations", "updated_at_ms")? {
        connection.execute_batch(
            "UPDATE streaming_sessions
             SET translation_target_language = COALESCE(
                 (
                     SELECT target_language FROM streaming_translations
                     WHERE session_id = streaming_sessions.id
                       AND target_language IN ('en', 'ru')
                     ORDER BY updated_at_ms DESC, target_language ASC
                     LIMIT 1
                 ),
                 'ru'
             );",
        )?;
    }
    Ok(())
}

const SCHEMA: &str = r#"
CREATE TABLE IF NOT EXISTS streaming_sessions (
    id INTEGER PRIMARY KEY,
    title TEXT NOT NULL,
    created_at_ms INTEGER NOT NULL,
    updated_at_ms INTEGER NOT NULL,
    status TEXT NOT NULL,
    translation_enabled INTEGER NOT NULL DEFAULT 0,
    translation_target_language TEXT NOT NULL DEFAULT 'ru'
        CHECK(translation_target_language IN ('en', 'ru'))
);

CREATE TABLE IF NOT EXISTS streaming_segments (
    session_id INTEGER NOT NULL REFERENCES streaming_sessions(id) ON DELETE CASCADE,
    window_index INTEGER NOT NULL,
    start_ms INTEGER NOT NULL CHECK(start_ms >= 0),
    end_ms INTEGER NOT NULL CHECK(end_ms >= start_ms),
    text TEXT NOT NULL,
    language TEXT NOT NULL,
    outcome_ok INTEGER NOT NULL,
    PRIMARY KEY (session_id, window_index)
);

CREATE TABLE IF NOT EXISTS streaming_mfu (
    session_id INTEGER PRIMARY KEY REFERENCES streaming_sessions(id) ON DELETE CASCADE,
    summary TEXT NOT NULL,
    decisions TEXT NOT NULL,
    action_items TEXT NOT NULL,
    open_questions TEXT NOT NULL,
    participants TEXT NOT NULL
);

CREATE TABLE IF NOT EXISTS streaming_prettified (
    session_id INTEGER PRIMARY KEY REFERENCES streaming_sessions(id) ON DELETE CASCADE,
    text TEXT NOT NULL
);

CREATE TABLE IF NOT EXISTS streaming_translations (
    session_id INTEGER NOT NULL REFERENCES streaming_sessions(id) ON DELETE CASCADE,
    window_index INTEGER NOT NULL,
    target_language TEXT NOT NULL,
    source_text TEXT NOT NULL,
    translated_text TEXT NOT NULL,
    updated_at_ms INTEGER NOT NULL,
    PRIMARY KEY (session_id, window_index, target_language)
);
"#;
