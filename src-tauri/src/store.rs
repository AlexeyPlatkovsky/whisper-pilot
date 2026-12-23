//! Local SQLite persistence for meetings, transcript segments, and mfu.

use crate::db;
use crate::error::{AppError, Result};
use rusqlite::{params, Connection, Row};
use std::path::Path;

mod speakers;
pub use speakers::SpeakerNames;

pub type MeetingId = i64;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NewMeeting {
    pub title: String,
    pub source_path: Option<String>,
    pub source_name: Option<String>,
    pub created_at_ms: i64,
    pub duration_ms: Option<i64>,
    pub language: String,
    pub status: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Meeting {
    pub id: MeetingId,
    pub title: String,
    pub source_path: Option<String>,
    pub source_name: Option<String>,
    pub created_at_ms: i64,
    pub duration_ms: Option<i64>,
    pub language: String,
    pub status: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MeetingSummary {
    pub id: MeetingId,
    pub title: String,
    pub created_at_ms: i64,
    pub duration_ms: Option<i64>,
    pub status: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NewSegment {
    pub ordinal: i64,
    pub start_ms: i64,
    pub end_ms: i64,
    pub text: String,
    pub speaker_id: Option<i64>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StoredSegment {
    pub meeting_id: MeetingId,
    pub ordinal: i64,
    pub start_ms: i64,
    pub end_ms: i64,
    pub text: String,
    pub speaker_id: Option<i64>,
}

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct MeetingMfu {
    pub meeting_id: MeetingId,
    pub summary: String,
    pub decisions: String,
    pub action_items: String,
    pub open_questions: String,
    pub participants: String,
}

pub struct Store {
    connection: Connection,
}

impl Store {
    pub fn open(app_support_dir: &Path) -> Result<Self> {
        Ok(Self {
            connection: db::open(app_support_dir)?,
        })
    }

    pub fn create_meeting(&self, meeting: NewMeeting) -> Result<Meeting> {
        let connection = &self.connection;
        connection
            .execute(
                "INSERT INTO meetings (title, source_path, source_name, created_at_ms, duration_ms, language, status)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
                params![
                    meeting.title,
                    meeting.source_path,
                    meeting.source_name,
                    meeting.created_at_ms,
                    meeting.duration_ms,
                    meeting.language,
                    meeting.status,
                ],
            )?;
        let id = connection.last_insert_rowid();
        meeting_by_id(&self.connection, id)?.ok_or_else(|| db::not_found("new transcription"))
    }

    pub fn get_meeting(&self, id: MeetingId) -> Result<Option<Meeting>> {
        meeting_by_id(&self.connection, id)
    }

    pub fn update_meeting(&self, meeting: &Meeting) -> Result<()> {
        update_meeting(&self.connection, meeting)
    }

    pub fn delete_meeting(&self, id: MeetingId) -> Result<()> {
        db::change(
            &self.connection,
            format_args!("transcription {id}"),
            "DELETE FROM meetings WHERE id = ?1",
            params![id],
        )
    }

    /// Atomically removes transcript-derived data while retaining the meeting
    /// row and its attached source, ready for a later re-transcription.
    pub fn clear_meeting_content(&self, id: MeetingId, language: &str) -> Result<()> {
        let transaction = db::write(&self.connection)?;
        db::change(
            &transaction,
            format_args!("transcription {id}"),
            "UPDATE meetings
             SET duration_ms = NULL, language = ?1,
                 status = CASE WHEN source_path IS NULL THEN 'no_files' ELSE 'ready' END
             WHERE id = ?2",
            params![language, id],
        )?;
        delete_transcript(&transaction, id)?;
        Ok(transaction.commit()?)
    }

    pub fn list_meetings(&self) -> Result<Vec<MeetingSummary>> {
        db::rows(
            &self.connection,
            "SELECT id, title, created_at_ms, duration_ms, status
             FROM meetings ORDER BY created_at_ms DESC, id DESC",
            [],
            summary_from_row,
        )
    }

    pub fn replace_segments(&self, meeting_id: MeetingId, segments: &[NewSegment]) -> Result<()> {
        validate_segments(segments)?;

        let transaction = db::write(&self.connection)?;
        if !meeting_exists(&transaction, meeting_id)? {
            return Err(db::not_found(format_args!("transcription {meeting_id}")));
        }
        replace_segments_in_transaction(&transaction, meeting_id, segments)?;
        Ok(transaction.commit()?)
    }

    /// Drop the transcript with its MFU and speaker names in one transaction.
    pub fn discard_transcript(&self, meeting_id: MeetingId) -> Result<()> {
        let transaction = db::write(&self.connection)?;
        delete_transcript(&transaction, meeting_id)?;
        Ok(transaction.commit()?)
    }

    /// Replace the transcript and mark its parent transcription complete in
    /// one SQLite transaction. A failed metadata update must never leave a
    /// newly-replaced transcript under stale meeting metadata.
    pub fn complete_transcript(&self, meeting: &Meeting, segments: &[NewSegment]) -> Result<()> {
        validate_segments(segments)?;

        let transaction = db::write(&self.connection)?;
        if !meeting_exists(&transaction, meeting.id)? {
            return Err(db::not_found(format_args!("transcription {}", meeting.id)));
        }
        // An MFU summarises one transcript. A speaker-id rewrite keeps the text.
        let previous = db::rows(
            &transaction,
            "SELECT text FROM segments WHERE meeting_id = ?1 ORDER BY ordinal",
            params![meeting.id],
            |row| row.get::<_, String>(0),
        )?;
        if !previous
            .iter()
            .eq(segments.iter().map(|segment| &segment.text))
        {
            transaction.execute("DELETE FROM mfu WHERE meeting_id = ?1", params![meeting.id])?;
        }
        replace_segments_in_transaction(&transaction, meeting.id, segments)?;
        update_meeting(&transaction, meeting)?;
        Ok(transaction.commit()?)
    }

    pub fn list_segments(&self, meeting_id: MeetingId) -> Result<Vec<StoredSegment>> {
        db::rows(
            &self.connection,
            "SELECT meeting_id, ordinal, start_ms, end_ms, text, speaker_id
             FROM segments WHERE meeting_id = ?1 ORDER BY ordinal ASC",
            params![meeting_id],
            segment_from_row,
        )
    }

    pub fn upsert_mfu(&self, mfu: &MeetingMfu) -> Result<()> {
        self.connection
            .execute(
                "INSERT INTO mfu (meeting_id, summary, decisions, action_items, open_questions, participants)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6)
                 ON CONFLICT(meeting_id) DO UPDATE SET
                    summary = excluded.summary,
                    decisions = excluded.decisions,
                    action_items = excluded.action_items,
                    open_questions = excluded.open_questions,
                    participants = excluded.participants",
                params![
                    mfu.meeting_id,
                    mfu.summary,
                    mfu.decisions,
                    mfu.action_items,
                    mfu.open_questions,
                    mfu.participants,
                ],
            )?;
        Ok(())
    }

    pub fn get_mfu(&self, meeting_id: MeetingId) -> Result<Option<MeetingMfu>> {
        db::row(
            &self.connection,
            "SELECT meeting_id, summary, decisions, action_items, open_questions, participants
             FROM mfu WHERE meeting_id = ?1",
            params![meeting_id],
            mfu_from_row,
        )
    }
}

pub(crate) fn migrate(connection: &Connection) -> Result<()> {
    db::rename_mfu_table(connection, "notes", "mfu", "meetings", "meeting_id")?;
    connection.execute_batch(SCHEMA)?;
    connection.execute_batch(speakers::SCHEMA)?;
    Ok(())
}

fn validate_segments(segments: &[NewSegment]) -> Result<()> {
    if let Some(segment) = segments
        .iter()
        .find(|segment| segment.end_ms < segment.start_ms)
    {
        return Err(AppError::Store(format!(
            "segment {} ends before it starts",
            segment.ordinal
        )));
    }
    Ok(())
}

fn delete_transcript(transaction: &Connection, id: MeetingId) -> Result<()> {
    for table in ["segments", "mfu", "speaker_names"] {
        transaction.execute(
            &format!("DELETE FROM {table} WHERE meeting_id = ?1"),
            params![id],
        )?;
    }
    Ok(())
}

fn replace_segments_in_transaction(
    transaction: &Connection,
    meeting_id: MeetingId,
    segments: &[NewSegment],
) -> Result<()> {
    transaction.execute(
        "DELETE FROM segments WHERE meeting_id = ?1",
        params![meeting_id],
    )?;
    for segment in segments {
        transaction.execute(
            "INSERT INTO segments (meeting_id, ordinal, start_ms, end_ms, text, speaker_id)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
            params![
                meeting_id,
                segment.ordinal,
                segment.start_ms,
                segment.end_ms,
                segment.text,
                segment.speaker_id,
            ],
        )?;
    }
    Ok(())
}

fn update_meeting(connection: &Connection, meeting: &Meeting) -> Result<()> {
    db::change(
        connection,
        format_args!("transcription {}", meeting.id),
        "UPDATE meetings
         SET title = ?1, source_path = ?2, source_name = ?3, created_at_ms = ?4,
             duration_ms = ?5, language = ?6, status = ?7
         WHERE id = ?8",
        params![
            meeting.title,
            meeting.source_path,
            meeting.source_name,
            meeting.created_at_ms,
            meeting.duration_ms,
            meeting.language,
            meeting.status,
            meeting.id,
        ],
    )
}

fn meeting_exists(connection: &Connection, meeting_id: MeetingId) -> Result<bool> {
    connection
        .query_row(
            "SELECT EXISTS(SELECT 1 FROM meetings WHERE id = ?1)",
            params![meeting_id],
            |row| row.get(0),
        )
        .map_err(AppError::from)
}

fn meeting_by_id(connection: &Connection, id: MeetingId) -> Result<Option<Meeting>> {
    db::row(
        connection,
        "SELECT id, title, source_path, source_name, created_at_ms, duration_ms, language, status
         FROM meetings WHERE id = ?1",
        params![id],
        meeting_from_row,
    )
}

fn meeting_from_row(row: &Row<'_>) -> rusqlite::Result<Meeting> {
    Ok(Meeting {
        id: row.get(0)?,
        title: row.get(1)?,
        source_path: row.get(2)?,
        source_name: row.get(3)?,
        created_at_ms: row.get(4)?,
        duration_ms: row.get(5)?,
        language: row.get(6)?,
        status: row.get(7)?,
    })
}

fn summary_from_row(row: &Row<'_>) -> rusqlite::Result<MeetingSummary> {
    Ok(MeetingSummary {
        id: row.get(0)?,
        title: row.get(1)?,
        created_at_ms: row.get(2)?,
        duration_ms: row.get(3)?,
        status: row.get(4)?,
    })
}

fn segment_from_row(row: &Row<'_>) -> rusqlite::Result<StoredSegment> {
    Ok(StoredSegment {
        meeting_id: row.get(0)?,
        ordinal: row.get(1)?,
        start_ms: row.get(2)?,
        end_ms: row.get(3)?,
        text: row.get(4)?,
        speaker_id: row.get(5)?,
    })
}

fn mfu_from_row(row: &Row<'_>) -> rusqlite::Result<MeetingMfu> {
    Ok(MeetingMfu {
        meeting_id: row.get(0)?,
        summary: row.get(1)?,
        decisions: row.get(2)?,
        action_items: row.get(3)?,
        open_questions: row.get(4)?,
        participants: row.get(5)?,
    })
}

const SCHEMA: &str = r#"
CREATE TABLE IF NOT EXISTS meetings (
    id INTEGER PRIMARY KEY,
    title TEXT NOT NULL,
    source_path TEXT,
    source_name TEXT,
    created_at_ms INTEGER NOT NULL,
    duration_ms INTEGER,
    language TEXT NOT NULL,
    status TEXT NOT NULL
);

CREATE TABLE IF NOT EXISTS segments (
    meeting_id INTEGER NOT NULL REFERENCES meetings(id) ON DELETE CASCADE,
    ordinal INTEGER NOT NULL,
    start_ms INTEGER NOT NULL CHECK(start_ms >= 0),
    end_ms INTEGER NOT NULL CHECK(end_ms >= start_ms),
    text TEXT NOT NULL,
    speaker_id INTEGER,
    PRIMARY KEY (meeting_id, ordinal)
);

CREATE TABLE IF NOT EXISTS mfu (
    meeting_id INTEGER PRIMARY KEY REFERENCES meetings(id) ON DELETE CASCADE,
    summary TEXT NOT NULL,
    decisions TEXT NOT NULL,
    action_items TEXT NOT NULL,
    open_questions TEXT NOT NULL,
    participants TEXT NOT NULL
);
"#;

#[cfg(test)]
#[path = "store/tests.rs"]
mod tests;
