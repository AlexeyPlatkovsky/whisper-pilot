//! Local SQLite persistence for Streaming sessions and their decoded
//! windows — a separate entity from `store.rs`'s meeting tables (WP-68 D5).
//! Windows are appended one at a time (`append_window`), not replaced
//! wholesale like `Store::replace_segments` — that incremental save is what
//! makes a session recoverable after a crash/quit. See
//! docs/architecture.md's Streaming Persistence section for the full
//! entity-shape and recovery-contract rationale.

use crate::db;
use crate::error::{AppError, Result};
use rusqlite::{params, Connection};
use std::path::Path;

mod migrations;
mod rows;
pub(crate) use migrations::migrate;
use rows::*;

pub type StreamingSessionId = i64;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NewStreamingSession {
    pub title: String,
    pub created_at_ms: i64,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StreamingSessionRecord {
    pub id: StreamingSessionId,
    pub title: String,
    pub created_at_ms: i64,
    pub updated_at_ms: i64,
    pub status: String,
    /// WP-101: whether Live Translation was left on for this session. This and
    /// the target language survive reopening and an app restart. Defaults to
    /// `false` for both a
    /// brand-new session and one that predates this column (see the
    /// `translation_enabled` migration below).
    pub translation_enabled: bool,
    /// The target column selected for Live Translation. It belongs to the
    /// session so reopening one cannot silently reinterpret persisted rows
    /// using another session's (or the UI default) language.
    pub translation_target_language: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StreamingSessionSummary {
    pub id: StreamingSessionId,
    pub title: String,
    pub created_at_ms: i64,
    pub updated_at_ms: i64,
    /// Captured timeline length, independent of wall-clock update times.
    pub duration_ms: i64,
    pub status: String,
    pub translation_enabled: bool,
    pub translation_target_language: String,
}

/// One decoded window's text, ready to append. `outcome_ok` distinguishes a
/// successful window (`text` is real transcript) from a fail-open skip
/// (`text` is empty, per `streaming_session::WindowResult`'s `Err` case) —
/// stored rather than inferred from `text.is_empty()`, since a genuinely
/// silent window (e.g. no speech in that span) is not an error and must not
/// look like one on replay.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NewStreamingWindow {
    pub window_index: i64,
    pub start_ms: i64,
    pub end_ms: i64,
    pub text: String,
    pub language: String,
    pub outcome_ok: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StoredStreamingWindow {
    pub session_id: StreamingSessionId,
    pub window_index: i64,
    pub start_ms: i64,
    pub end_ms: i64,
    pub text: String,
    pub language: String,
    pub outcome_ok: bool,
}

/// Structured MFU/Craft MFU for a Streaming session — parallel to
/// `store::MeetingMfu`, one row per session (upserted on re-Craft).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StreamingMfu {
    pub session_id: StreamingSessionId,
    pub summary: String,
    pub decisions: String,
    pub action_items: String,
    pub open_questions: String,
    pub participants: String,
}

/// One window's translation into a target language (WP-92; one row per
/// window rather than per paragraph as of WP-103), keyed by `(session_id,
/// window_index, target_language)` — `window_index` is that window's own
/// index, matching `NewStreamingWindow`/`StoredStreamingWindow`'s field of
/// the same name. `source_text` is stored with it, so that a caller can see
/// when the phrase has changed since.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StreamingTranslation {
    pub session_id: StreamingSessionId,
    pub window_index: i64,
    pub target_language: String,
    pub source_text: String,
    pub translated_text: String,
    pub updated_at_ms: i64,
}

/// Session lifecycle statuses. Plain strings in the schema (matching
/// `store.rs`'s `meetings.status` convention), typed at the call site so a
/// typo can't silently create a fourth status.
pub mod status {
    pub const ACTIVE: &str = "active";
    pub const STOPPED: &str = "stopped";
}

pub struct StreamingStore {
    connection: Connection,
}

impl StreamingStore {
    pub fn open(app_support_dir: &Path) -> Result<Self> {
        Ok(Self {
            connection: db::open(app_support_dir)?,
        })
    }

    pub fn create_session(&self, session: NewStreamingSession) -> Result<StreamingSessionRecord> {
        let connection = &self.connection;
        connection.execute(
            "INSERT INTO streaming_sessions (title, created_at_ms, updated_at_ms, status)
             VALUES (?1, ?2, ?2, ?3)",
            params![session.title, session.created_at_ms, status::STOPPED],
        )?;
        let id = connection.last_insert_rowid();
        session_by_id(&self.connection, id)?.ok_or_else(|| db::not_found("new meeting"))
    }

    pub fn get_session(&self, id: StreamingSessionId) -> Result<Option<StreamingSessionRecord>> {
        session_by_id(&self.connection, id)
    }

    pub fn rename_session(&self, id: StreamingSessionId, title: &str) -> Result<()> {
        db::change(
            &self.connection,
            format_args!("meeting {id}"),
            "UPDATE streaming_sessions SET title = ?1 WHERE id = ?2",
            params![title, id],
        )
    }

    /// Persists the Live Translation on/off choice for one session (WP-101),
    /// mirroring `rename_session`'s single-field-update shape and error
    /// handling for an unknown session id.
    pub fn set_translation_enabled(&self, id: StreamingSessionId, enabled: bool) -> Result<()> {
        db::change(
            &self.connection,
            format_args!("meeting {id}"),
            "UPDATE streaming_sessions SET translation_enabled = ?1 WHERE id = ?2",
            params![enabled, id],
        )
    }

    pub fn set_translation_target_language(
        &self,
        id: StreamingSessionId,
        target_language: &str,
    ) -> Result<()> {
        if !matches!(target_language, "en" | "ru") {
            return Err(AppError::Store(format!(
                "unsupported Meeting translation target language: {target_language}"
            )));
        }
        db::change(
            &self.connection,
            format_args!("meeting {id}"),
            "UPDATE streaming_sessions SET translation_target_language = ?1 WHERE id = ?2",
            params![target_language, id],
        )
    }

    pub fn delete_session(&self, id: StreamingSessionId) -> Result<()> {
        db::change(
            &self.connection,
            format_args!("meeting {id}"),
            "DELETE FROM streaming_sessions WHERE id = ?1",
            params![id],
        )
    }

    /// Atomically clears all content derived from captured audio while keeping
    /// the stopped session and its UI preferences.
    pub fn clear_session_content(&self, id: StreamingSessionId) -> Result<()> {
        let transaction = db::write(&self.connection)?;
        let status = db::row(
            &transaction,
            "SELECT status FROM streaming_sessions WHERE id = ?1",
            params![id],
            |row| row.get::<_, String>(0),
        )?
        .ok_or_else(|| db::not_found(format_args!("meeting {id}")))?;
        if status != status::STOPPED {
            return Err(AppError::Capture(
                "cannot clear a Meeting while capture is active".to_string(),
            ));
        }
        for table in [
            "streaming_translations",
            "streaming_prettified",
            "streaming_mfu",
            "streaming_segments",
        ] {
            transaction.execute(
                &format!("DELETE FROM {table} WHERE session_id = ?1"),
                params![id],
            )?;
        }
        transaction.execute(
            "UPDATE streaming_sessions SET updated_at_ms = created_at_ms WHERE id = ?1",
            params![id],
        )?;
        Ok(transaction.commit()?)
    }

    pub fn list_sessions(&self) -> Result<Vec<StreamingSessionSummary>> {
        db::rows(
            &self.connection,
            "SELECT id, title, created_at_ms, updated_at_ms, status, translation_enabled,
                    translation_target_language,
                    COALESCE((SELECT MAX(end_ms) FROM streaming_segments
                              WHERE session_id = streaming_sessions.id), 0)
             FROM streaming_sessions ORDER BY updated_at_ms DESC, id DESC",
            [],
            summary_from_row,
        )
    }

    /// Saves one phrase. A repeated save of the same phrase replaces it.
    pub fn append_window(
        &self,
        session_id: StreamingSessionId,
        window: &NewStreamingWindow,
        now_ms: i64,
    ) -> Result<()> {
        let transaction = db::write(&self.connection)?;
        db::change(
            &transaction,
            format_args!("meeting {session_id}"),
            "UPDATE streaming_sessions SET updated_at_ms = ?1 WHERE id = ?2",
            params![now_ms, session_id],
        )?;
        transaction.execute(
            "INSERT INTO streaming_segments
                (session_id, window_index, start_ms, end_ms, text, language, outcome_ok)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)
             ON CONFLICT(session_id, window_index) DO UPDATE SET
                start_ms = excluded.start_ms,
                end_ms = excluded.end_ms,
                text = excluded.text,
                language = excluded.language,
                outcome_ok = excluded.outcome_ok",
            params![
                session_id,
                window.window_index,
                window.start_ms,
                window.end_ms,
                window.text,
                window.language,
                window.outcome_ok,
            ],
        )?;
        if !window.text.trim().is_empty() {
            // An accepted Prettify text replaces the whole transcript on
            // screen, so it would hide everything said after it.
            transaction.execute(
                "DELETE FROM streaming_prettified WHERE session_id = ?1",
                params![session_id],
            )?;
        }
        Ok(transaction.commit()?)
    }

    pub fn list_windows(
        &self,
        session_id: StreamingSessionId,
    ) -> Result<Vec<StoredStreamingWindow>> {
        db::rows(
            &self.connection,
            "SELECT session_id, window_index, start_ms, end_ms, text, language, outcome_ok
             FROM streaming_segments WHERE session_id = ?1 ORDER BY window_index ASC",
            params![session_id],
            window_from_row,
        )
    }

    /// Saves the user's correction of one phrase. A stored cleaned text would
    /// hide it, so that goes; translations notice the change by themselves.
    pub fn update_window_text(
        &self,
        id: StreamingSessionId,
        window_index: i64,
        text: &str,
    ) -> Result<()> {
        let transaction = db::write(&self.connection)?;
        db::change(
            &transaction,
            format_args!("editable phrase of meeting {id}"),
            "UPDATE streaming_segments SET text = ?1
             WHERE session_id = ?2 AND window_index = ?3 AND outcome_ok = 1
               AND EXISTS (SELECT 1 FROM streaming_sessions WHERE id = ?2 AND status = ?4)",
            params![text, id, window_index, status::STOPPED],
        )?;
        transaction.execute(
            "DELETE FROM streaming_prettified WHERE session_id = ?1",
            params![id],
        )?;
        Ok(transaction.commit()?)
    }

    /// Cheap pre-inference guard for Live Translation. Failed capture spans
    /// and stale UI text must never consume a local LLM job.
    pub fn translation_source_is_available(
        &self,
        session_id: StreamingSessionId,
        window_index: i64,
        source_text: &str,
    ) -> Result<bool> {
        let exists = self.connection.query_row(
            "SELECT EXISTS (
                 SELECT 1 FROM streaming_segments
                 WHERE session_id = ?1
                   AND window_index = ?2
                   AND outcome_ok = 1
                   AND text = ?3
             )",
            params![session_id, window_index, source_text],
            |row| row.get::<_, i64>(0),
        )?;
        Ok(exists != 0)
    }

    pub fn mark_stopped(&self, id: StreamingSessionId, now_ms: i64) -> Result<()> {
        db::change(
            &self.connection,
            format_args!("meeting {id}"),
            "UPDATE streaming_sessions SET status = ?1, updated_at_ms = ?2 WHERE id = ?3",
            params![status::STOPPED, now_ms, id],
        )
    }

    /// Launch-only: no capture survives the process, so any `active` row was
    /// cut off by a quit or crash. Keeps `updated_at_ms` to preserve ordering.
    pub fn stop_interrupted_sessions(&self) -> Result<usize> {
        self.connection
            .execute(
                "UPDATE streaming_sessions SET status = ?1 WHERE status = ?2",
                params![status::STOPPED, status::ACTIVE],
            )
            .map_err(AppError::from)
    }

    /// Inverse of `mark_stopped` — flips a stopped session back to active so
    /// capture can resume into it. Callers are responsible for confirming the
    /// session is actually `STOPPED` first; this does not itself validate the
    /// prior status.
    pub fn mark_active(&self, id: StreamingSessionId, now_ms: i64) -> Result<()> {
        db::change(
            &self.connection,
            format_args!("meeting {id}"),
            "UPDATE streaming_sessions SET status = ?1, updated_at_ms = ?2 WHERE id = ?3",
            params![status::ACTIVE, now_ms, id],
        )
    }

    pub fn upsert_mfu(&self, mfu: &StreamingMfu) -> Result<()> {
        let changed = self.connection.execute(
            "INSERT INTO streaming_mfu
                (session_id, summary, decisions, action_items, open_questions, participants,
                 covers_until_ms)
             SELECT ?1, ?2, ?3, ?4, ?5, ?6,
                (SELECT MAX(end_ms) FROM streaming_segments
                 WHERE session_id = ?1 AND TRIM(text) <> '')
             WHERE EXISTS (
                 SELECT 1 FROM streaming_segments
                 WHERE session_id = ?1 AND outcome_ok = 1 AND TRIM(text) <> ''
             )
             ON CONFLICT(session_id) DO UPDATE SET
                summary = excluded.summary,
                decisions = excluded.decisions,
                action_items = excluded.action_items,
                open_questions = excluded.open_questions,
                participants = excluded.participants,
                covers_until_ms = excluded.covers_until_ms",
            params![
                mfu.session_id,
                mfu.summary,
                mfu.decisions,
                mfu.action_items,
                mfu.open_questions,
                mfu.participants,
            ],
        )?;
        if changed == 0 {
            return Err(AppError::Store(format!(
                "meeting {} has no transcript for MFU",
                mfu.session_id
            )));
        }
        Ok(())
    }

    /// Saves the user's edits. What part of the meeting it covers stays as is.
    pub fn update_mfu(&self, mfu: &StreamingMfu) -> Result<()> {
        db::change(
            &self.connection,
            format_args!("MFU of meeting {}", mfu.session_id),
            "UPDATE streaming_mfu SET summary = ?2, decisions = ?3, action_items = ?4,
                    open_questions = ?5, participants = ?6
             WHERE session_id = ?1",
            params![
                mfu.session_id,
                mfu.summary,
                mfu.decisions,
                mfu.action_items,
                mfu.open_questions,
                mfu.participants,
            ],
        )
    }

    pub fn get_mfu(&self, session_id: StreamingSessionId) -> Result<Option<StreamingMfu>> {
        db::row(
            &self.connection,
            "SELECT session_id, summary, decisions, action_items, open_questions, participants
             FROM streaming_mfu WHERE session_id = ?1",
            params![session_id],
            mfu_from_row,
        )
    }

    /// True when something was said after the part this MFU summarizes.
    pub fn mfu_is_outdated(&self, session_id: StreamingSessionId) -> Result<bool> {
        self.connection
            .query_row(
                "SELECT EXISTS(
                     SELECT 1 FROM streaming_mfu JOIN streaming_segments USING (session_id)
                     WHERE session_id = ?1 AND TRIM(text) <> '' AND end_ms > covers_until_ms
                 )",
                params![session_id],
                |row| row.get(0),
            )
            .map_err(AppError::from)
    }

    pub fn upsert_prettified(&self, session_id: StreamingSessionId, text: &str) -> Result<()> {
        let changed = self.connection.execute(
            "INSERT INTO streaming_prettified (session_id, text)
             SELECT ?1, ?2
             WHERE EXISTS (
                 SELECT 1 FROM streaming_segments
                 WHERE session_id = ?1 AND outcome_ok = 1 AND TRIM(text) <> ''
             )
             ON CONFLICT(session_id) DO UPDATE SET text = excluded.text",
            params![session_id, text],
        )?;
        if changed == 0 {
            return Err(AppError::Store(format!(
                "meeting {session_id} has no transcript to prettify"
            )));
        }
        Ok(())
    }

    pub fn get_prettified(&self, session_id: StreamingSessionId) -> Result<Option<String>> {
        db::row(
            &self.connection,
            "SELECT text FROM streaming_prettified WHERE session_id = ?1",
            params![session_id],
            |row| row.get(0),
        )
    }

    pub fn delete_prettified(&self, session_id: StreamingSessionId) -> Result<()> {
        self.connection.execute(
            "DELETE FROM streaming_prettified WHERE session_id = ?1",
            params![session_id],
        )?;
        Ok(())
    }

    /// Atomically persist an inferred translation only while both the
    /// session toggle and source window still match the request that entered
    /// inference. The single INSERT ... SELECT closes the cancellation/source
    /// TOCTOU window without holding a database lock while the model runs.
    pub fn upsert_translation(&self, translation: &StreamingTranslation) -> Result<bool> {
        let changed = self.connection
            .execute(
                "INSERT INTO streaming_translations
                    (session_id, window_index, target_language, source_text, translated_text, updated_at_ms)
                 SELECT ?1, ?2, ?3, ?4, ?5, ?6
                 WHERE EXISTS (
                    SELECT 1
                    FROM streaming_sessions AS session
                    JOIN streaming_segments AS window ON window.session_id = session.id
                    WHERE session.id = ?1
                      AND session.translation_enabled = 1
                      AND window.window_index = ?2
                      AND window.outcome_ok = 1
                      AND window.text = ?4
                 )
                 ON CONFLICT(session_id, window_index, target_language) DO UPDATE SET
                    source_text = excluded.source_text,
                    translated_text = excluded.translated_text,
                    updated_at_ms = excluded.updated_at_ms",
                params![
                    translation.session_id,
                    translation.window_index,
                    translation.target_language,
                    translation.source_text,
                    translation.translated_text,
                    translation.updated_at_ms,
                ],
            )?;
        Ok(changed == 1)
    }

    /// All stored translations for one session and target language, ordered
    /// by window position.
    pub fn list_translations(
        &self,
        session_id: StreamingSessionId,
        target_language: &str,
    ) -> Result<Vec<StreamingTranslation>> {
        db::rows(&self.connection, "SELECT session_id, window_index, target_language, source_text, translated_text, updated_at_ms
                 FROM streaming_translations
                 WHERE session_id = ?1 AND target_language = ?2
                 ORDER BY window_index ASC", params![session_id, target_language], translation_from_row)
    }
}

#[cfg(test)]
mod tests;
