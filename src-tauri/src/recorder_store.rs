//! Recorder-only SQLite entities and recovery reconciliation.
use crate::db;
use crate::error::{AppError, Result};
use crate::recorder_audio::{finalize_partial_caf, read_caf_metadata, RecorderAudioWriter};
use rusqlite::{params, Connection, Row};
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

mod clear;
mod recovery;
mod schema;
mod sessions;
pub(crate) use schema::migrate;

fn clear_quarantine_path(path: &Path) -> PathBuf {
    let mut quarantine = path.as_os_str().to_os_string();
    quarantine.push(".clearing");
    PathBuf::from(quarantine)
}

fn restore_quarantined_audio(quarantined: &[(PathBuf, PathBuf)]) -> std::io::Result<()> {
    for (original, quarantine) in quarantined.iter().rev() {
        if quarantine.exists() {
            std::fs::rename(quarantine, original)?;
        }
    }
    Ok(())
}

pub type RecorderSessionId = i64;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RecorderStatus {
    Recording,
    Finalizing,
    Completed,
    Recoverable,
    DeleteFailed,
}

impl RecorderStatus {
    fn as_str(self) -> &'static str {
        match self {
            Self::Recording => "recording",
            Self::Finalizing => "finalizing",
            Self::Completed => "completed",
            Self::Recoverable => "recoverable",
            Self::DeleteFailed => "delete_failed",
        }
    }

    fn parse(value: &str) -> rusqlite::Result<Self> {
        match value {
            "recording" => Ok(Self::Recording),
            "finalizing" => Ok(Self::Finalizing),
            "completed" => Ok(Self::Completed),
            "recoverable" => Ok(Self::Recoverable),
            "delete_failed" => Ok(Self::DeleteFailed),
            other => Err(rusqlite::Error::FromSqlConversionFailure(
                0,
                rusqlite::types::Type::Text,
                format!("unknown Recorder status: {other}").into(),
            )),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NewRecorderSession {
    pub title: String,
    pub created_at_ms: i64,
    pub sample_rate: u32,
    pub asr_model_id: String,
    pub asr_engine: String,
    pub asr_language: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RecorderSession {
    pub id: RecorderSessionId,
    pub title: String,
    pub created_at_ms: i64,
    pub updated_at_ms: i64,
    pub sample_rate: u32,
    pub duration_ms: i64,
    pub status: RecorderStatus,
    pub is_draft: bool,
    pub audio_path: PathBuf,
    pub recovery_reason: Option<String>,
    pub asr_model_id: String,
    pub asr_engine: String,
    pub asr_language: String,
    /// First sample whose text still comes from the live decode; `None` when
    /// the whole transcript is final.
    pub refine_from_sample: Option<u64>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RecorderSegment {
    pub id: i64,
    pub session_id: RecorderSessionId,
    pub start_sample: u64,
    pub end_sample: u64,
    pub text: String,
    pub language: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NewRecorderSegment {
    pub start_sample: u64,
    pub end_sample: u64,
    pub text: String,
    pub language: String,
}

pub struct RecorderStore {
    connection: Connection,
    recordings_dir: PathBuf,
}

impl RecorderStore {
    pub fn open(app_support_dir: &Path) -> Result<Self> {
        let store = Self::open_runtime(app_support_dir)?;
        store.reconcile_interrupted_sessions()?;
        Ok(store)
    }

    /// Opens the shared store without interpreting an actively-written
    /// `.partial` as a launch interruption. Production performs reconciliation
    /// once during app setup, then uses this path for live commands/workers.
    pub(crate) fn open_runtime(app_support_dir: &Path) -> Result<Self> {
        let recordings_dir = app_support_dir.join("recordings");
        std::fs::create_dir_all(&recordings_dir)?;
        Ok(Self {
            connection: db::open(app_support_dir)?,
            recordings_dir,
        })
    }

    pub fn get_session(&self, id: RecorderSessionId) -> Result<Option<RecorderSession>> {
        db::row(
            &self.connection,
            SESSION_SELECT_BY_ID,
            params![id],
            session_from_row,
        )
    }

    fn session(&self, id: RecorderSessionId) -> Result<RecorderSession> {
        self.get_session(id)?
            .ok_or_else(|| db::not_found(format_args!("Recorder session {id}")))
    }

    pub fn list_sessions(&self) -> Result<Vec<RecorderSession>> {
        db::rows(
            &self.connection,
            &format!(
                "{} ORDER BY updated_at_ms DESC, id DESC",
                SESSION_SELECT_BASE
            ),
            [],
            session_from_row,
        )
    }

    pub fn rename_session(&self, id: RecorderSessionId, title: &str) -> Result<()> {
        db::change(
            &self.connection,
            format_args!("Recorder session {id}"),
            "UPDATE recorder_sessions SET title = ?1 WHERE id = ?2",
            params![title, id],
        )
    }

    pub fn append_segment(
        &self,
        session_id: RecorderSessionId,
        segment: NewRecorderSegment,
    ) -> Result<RecorderSegment> {
        let NewRecorderSegment {
            start_sample,
            end_sample,
            text,
            language,
        } = segment;
        if end_sample < start_sample {
            return Err(AppError::Store(
                "Recorder segment ends before it starts".into(),
            ));
        }
        let transaction = db::write(&self.connection)?;
        let sample_rate: u32 = db::row(
            &transaction,
            "SELECT sample_rate FROM recorder_sessions WHERE id = ?1",
            params![session_id],
            |row| row.get(0),
        )?
        .ok_or_else(|| db::not_found(format_args!("Recorder session {session_id}")))?;
        transaction.execute(
            "INSERT INTO recorder_segments
                (session_id, start_sample, end_sample, text, language)
             VALUES (?1, ?2, ?3, ?4, ?5)",
            params![session_id, start_sample, end_sample, text, language],
        )?;
        let id = transaction.last_insert_rowid();
        let duration_ms = end_sample.saturating_mul(1_000) / u64::from(sample_rate);
        transaction
            .execute(
                "UPDATE recorder_sessions
                 SET duration_ms = MAX(duration_ms, ?1), updated_at_ms = MAX(updated_at_ms, created_at_ms + ?1)
                 WHERE id = ?2",
                params![duration_ms, session_id],
            )?;
        transaction.commit()?;
        Ok(RecorderSegment {
            id,
            session_id,
            start_sample,
            end_sample,
            text,
            language,
        })
    }

    pub fn list_segments(&self, session_id: RecorderSessionId) -> Result<Vec<RecorderSegment>> {
        db::rows(
            &self.connection,
            "SELECT id, session_id, start_sample, end_sample, text, language
             FROM recorder_segments WHERE session_id = ?1 ORDER BY start_sample, id",
            params![session_id],
            segment_from_row,
        )
    }

    /// Replace the provisional live-decode rows starting at `from_sample` with
    /// the authoritative quality pass. Earlier rows belong to a recording that
    /// was already complete and may hold the user's edits, so they stay.
    /// Deletion and insertion share one transaction, so a crash or invalid
    /// result can never leave a half-replaced transcript.
    pub fn replace_transcript(
        &self,
        session_id: RecorderSessionId,
        from_sample: u64,
        segments: Vec<NewRecorderSegment>,
    ) -> Result<()> {
        for segment in &segments {
            if segment.end_sample < segment.start_sample {
                return Err(AppError::Store(
                    "Recorder replacement segment ends before it starts".into(),
                ));
            }
            if segment.start_sample < from_sample {
                return Err(AppError::Store(
                    "Recorder replacement segment starts before the replaced part".into(),
                ));
            }
        }

        let transaction = db::write(&self.connection)?;
        let status = db::row(
            &transaction,
            "SELECT status FROM recorder_sessions WHERE id = ?1",
            params![session_id],
            |row| row.get::<_, String>(0),
        )?
        .ok_or_else(|| db::not_found(format_args!("Recorder session {session_id}")))?;
        if status != "finalizing" {
            return Err(AppError::Store(format!(
                "Recorder session {session_id} can only be refined while finalizing"
            )));
        }

        transaction.execute(
            "DELETE FROM recorder_polished WHERE session_id = ?1",
            params![session_id],
        )?;
        transaction.execute(
            "DELETE FROM recorder_segments WHERE session_id = ?1 AND start_sample >= ?2",
            params![session_id, from_sample],
        )?;
        for segment in segments {
            transaction.execute(
                "INSERT INTO recorder_segments
                    (session_id, start_sample, end_sample, text, language)
                 VALUES (?1, ?2, ?3, ?4, ?5)",
                params![
                    session_id,
                    segment.start_sample,
                    segment.end_sample,
                    segment.text,
                    segment.language
                ],
            )?;
        }
        transaction.execute(
            "UPDATE recorder_sessions SET refine_from_sample = NULL WHERE id = ?1",
            params![session_id],
        )?;
        Ok(transaction.commit()?)
    }

    /// Refuses a live recording: the text would hide what is being said.
    pub fn upsert_polished(&self, session_id: RecorderSessionId, text: &str) -> Result<()> {
        db::change(
            &self.connection,
            format_args!("Recorder session {session_id}"),
            "INSERT INTO recorder_polished (session_id, text)
             SELECT ?1, ?2
             WHERE EXISTS (
                 SELECT 1 FROM recorder_sessions
                 WHERE id = ?1 AND is_draft = 0
                     AND status NOT IN ('recording', 'finalizing')
             ) AND EXISTS (
                 SELECT 1 FROM recorder_segments WHERE session_id = ?1
             )
             ON CONFLICT(session_id) DO UPDATE SET text = excluded.text",
            params![session_id, text],
        )
    }

    pub fn get_polished(&self, session_id: RecorderSessionId) -> Result<Option<String>> {
        db::row(
            &self.connection,
            "SELECT text FROM recorder_polished WHERE session_id = ?1",
            params![session_id],
            |row| row.get(0),
        )
    }

    pub fn delete_polished(&self, session_id: RecorderSessionId) -> Result<()> {
        self.session(session_id)?;
        self.connection.execute(
            "DELETE FROM recorder_polished WHERE session_id = ?1",
            params![session_id],
        )?;
        Ok(())
    }

    pub fn clear_recording(&self, session_id: RecorderSessionId) -> Result<()> {
        clear::clear_recording(self, session_id)
    }

    pub fn update_segment_text(
        &self,
        session_id: RecorderSessionId,
        segment_id: i64,
        text: &str,
    ) -> Result<()> {
        db::change(
            &self.connection,
            format_args!("Recorder segment {segment_id}"),
            "UPDATE recorder_segments SET text = ?1 WHERE id = ?2 AND session_id = ?3",
            params![text, segment_id, session_id],
        )
    }

    pub fn mark_finalizing(&self, id: RecorderSessionId) -> Result<RecorderSession> {
        self.set_status(id, RecorderStatus::Finalizing, None)?;
        self.session(id)
    }

    pub fn mark_completed(&self, id: RecorderSessionId) -> Result<RecorderSession> {
        let session = self.session(id)?;
        let partial = RecorderAudioWriter::partial_path_for(&session.audio_path);
        if !session.audio_path.is_file() || partial.exists() {
            return Err(AppError::Store(
                "Recorder completion requires exactly one atomically finalized audio file".into(),
            ));
        }
        if !matches!(
            session.status,
            RecorderStatus::Finalizing | RecorderStatus::Recoverable
        ) {
            return Err(AppError::Store(format!(
                "Recorder session {id} cannot complete from {:?}",
                session.status
            )));
        }
        let metadata = read_caf_metadata(&session.audio_path)?;
        if metadata.sample_rate != session.sample_rate {
            return Err(AppError::Store(format!(
                "Recorder audio sample rate {} does not match session sample rate {}",
                metadata.sample_rate, session.sample_rate
            )));
        }
        let duration_ms = metadata.frames.saturating_mul(1_000) / u64::from(metadata.sample_rate);
        self.connection.execute(
            "UPDATE recorder_sessions
             SET status = 'completed', recovery_reason = NULL, duration_ms = ?1,
                 refine_from_sample = NULL,
                 updated_at_ms = MAX(updated_at_ms, created_at_ms + ?1)
             WHERE id = ?2",
            params![duration_ms, id],
        )?;
        self.session(id)
    }

    /// Promote the audio of an interrupted capture and move the session to
    /// Finalizing. The caller rebuilds the text from `refine_from_sample` and
    /// then marks it completed; a crash in between makes it recoverable again.
    pub fn begin_recovery(&self, id: RecorderSessionId) -> Result<RecorderSession> {
        let session = self.session(id)?;
        if session.status != RecorderStatus::Recoverable {
            return Err(AppError::Store(format!(
                "Recorder session {id} can only be recovered from Recoverable"
            )));
        }
        let partial = RecorderAudioWriter::partial_path_for(&session.audio_path);
        match (session.audio_path.is_file(), partial.is_file()) {
            (true, true) => {
                // A continuation partial holds the old PCM plus the new tail.
                // A shorter one is a cut-off copy with nothing of its own.
                let final_len = session.audio_path.metadata()?.len();
                if read_caf_metadata(&session.audio_path).is_ok()
                    && partial.metadata()?.len() < final_len
                {
                    std::fs::remove_file(&partial)?;
                } else {
                    finalize_partial_caf(&session.audio_path)?;
                }
            }
            (false, false) => {
                return Err(AppError::Store(
                    "Recorder recovery found no audio artifact; delete the session".into(),
                ))
            }
            (false, true) => {
                finalize_partial_caf(&session.audio_path)?;
            }
            (true, false) => {}
        }
        self.mark_finalizing(id)
    }

    pub fn mark_recoverable(&self, id: RecorderSessionId, reason: &str) -> Result<RecorderSession> {
        self.set_status(id, RecorderStatus::Recoverable, Some(reason))?;
        self.session(id)
    }

    pub fn get_segment(
        &self,
        session_id: RecorderSessionId,
        segment_id: i64,
    ) -> Result<Option<RecorderSegment>> {
        db::row(
            &self.connection,
            "SELECT id, session_id, start_sample, end_sample, text, language
             FROM recorder_segments WHERE session_id = ?1 AND id = ?2",
            params![session_id, segment_id],
            segment_from_row,
        )
    }

    pub fn delete_session(&self, id: RecorderSessionId) -> Result<()> {
        let session = self.session(id)?;
        if matches!(
            session.status,
            RecorderStatus::Recording | RecorderStatus::Finalizing
        ) {
            return Err(AppError::Store(format!(
                "Recorder session {id} cannot be deleted while active"
            )));
        }
        // Keep the row and its audio recoverable until the database deletion
        // commits. Deleting the file first could leave a completed row which
        // claims an audio artifact that no longer exists when SQLite rejects
        // the delete (lock, trigger, or disk failure).
        let partial = RecorderAudioWriter::partial_path_for(&session.audio_path);
        let artifacts = [session.audio_path.clone(), partial];
        let mut quarantined = Vec::with_capacity(artifacts.len());
        for original in artifacts {
            if !original.exists() {
                continue;
            }
            if !original.is_file() {
                let message = format!(
                    "Recorder audio cleanup failed: {} is not a file",
                    original.display()
                );
                let _ = self.set_status(id, RecorderStatus::DeleteFailed, Some(&message));
                return Err(AppError::Io(message));
            }
            let quarantine = clear_quarantine_path(&original);
            if quarantine.exists() {
                let message = format!(
                    "Recorder audio cleanup is already pending at {}",
                    quarantine.display()
                );
                let _ = self.set_status(id, RecorderStatus::DeleteFailed, Some(&message));
                return Err(AppError::Io(message));
            }
            if let Err(error) = std::fs::rename(&original, &quarantine) {
                let rollback = restore_quarantined_audio(&quarantined);
                let detail = rollback.err().map_or_else(String::new, |restore_error| {
                    format!("; rollback also failed: {restore_error}")
                });
                let message = format!("Recorder audio cleanup failed: {error}{detail}");
                let _ = self.set_status(id, RecorderStatus::DeleteFailed, Some(&message));
                return Err(AppError::Io(message));
            }
            quarantined.push((original, quarantine));
        }

        let deletion = (|| -> Result<()> {
            let transaction = db::write(&self.connection)?;
            for (_, quarantine) in &quarantined {
                transaction
                    .execute(
                        "INSERT OR IGNORE INTO recorder_cleanup_tombstones (quarantine_path) VALUES (?1)",
                        params![quarantine.to_string_lossy()],
                    )?;
            }
            db::change(
                &transaction,
                format_args!("Recorder session {id}"),
                "DELETE FROM recorder_sessions WHERE id = ?1",
                params![id],
            )?;
            Ok(transaction.commit()?)
        })();
        if let Err(error) = deletion {
            let restore = restore_quarantined_audio(&quarantined);
            let detail = restore.err().map_or_else(String::new, |restore_error| {
                format!("; audio rollback also failed: {restore_error}")
            });
            let message = format!("Recorder deletion failed: {error}{detail}");
            let _ = self.set_status(id, RecorderStatus::DeleteFailed, Some(&message));
            return Err(AppError::Store(message));
        }

        for (_, quarantine) in quarantined {
            if let Err(error) = std::fs::remove_file(&quarantine) {
                log::warn!(
                    "Recorder delete committed but quarantine cleanup failed at {}: {error}",
                    quarantine.display()
                );
                continue;
            }
            if let Err(error) = self.connection.execute(
                "DELETE FROM recorder_cleanup_tombstones WHERE quarantine_path = ?1",
                params![quarantine.to_string_lossy()],
            ) {
                log::warn!(
                    "Recorder delete removed {} but could not clear its recovery tombstone: {error}",
                    quarantine.display()
                );
            }
        }
        Ok(())
    }

    #[cfg_attr(not(target_os = "macos"), allow(dead_code))]
    pub(crate) fn discard_failed_start(&self, id: RecorderSessionId) -> Result<()> {
        let session = self.session(id)?;
        if !matches!(
            session.status,
            RecorderStatus::Recording | RecorderStatus::Finalizing
        ) {
            return Err(AppError::Store(format!(
                "Recorder session {id} is no longer a failed startup"
            )));
        }
        let partial = RecorderAudioWriter::partial_path_for(&session.audio_path);
        for path in [&session.audio_path, &partial] {
            if path.is_file() {
                std::fs::remove_file(path)?;
            }
        }
        db::change(
            &self.connection,
            format_args!("Recorder session {id}"),
            "DELETE FROM recorder_sessions WHERE id = ?1",
            params![id],
        )
    }

    fn set_status(
        &self,
        id: RecorderSessionId,
        status: RecorderStatus,
        reason: Option<&str>,
    ) -> Result<()> {
        db::change(
            &self.connection,
            format_args!("Recorder session {id}"),
            "UPDATE recorder_sessions SET status = ?1, recovery_reason = ?2 WHERE id = ?3",
            params![status.as_str(), reason, id],
        )
    }
}

const SESSION_SELECT_BASE: &str =
    "SELECT id, title, created_at_ms, updated_at_ms, sample_rate, duration_ms, status, audio_path, recovery_reason, asr_model_id, asr_engine, asr_language, is_draft, refine_from_sample FROM recorder_sessions";
const SESSION_SELECT_BY_ID: &str =
    "SELECT id, title, created_at_ms, updated_at_ms, sample_rate, duration_ms, status, audio_path, recovery_reason, asr_model_id, asr_engine, asr_language, is_draft, refine_from_sample FROM recorder_sessions WHERE id = ?1";

fn session_from_row(row: &Row<'_>) -> rusqlite::Result<RecorderSession> {
    let status: String = row.get(6)?;
    Ok(RecorderSession {
        id: row.get(0)?,
        title: row.get(1)?,
        created_at_ms: row.get(2)?,
        updated_at_ms: row.get(3)?,
        sample_rate: row.get(4)?,
        duration_ms: row.get(5)?,
        status: RecorderStatus::parse(&status)?,
        is_draft: row.get(12)?,
        audio_path: PathBuf::from(row.get::<_, String>(7)?),
        recovery_reason: row.get(8)?,
        asr_model_id: row.get(9)?,
        asr_engine: row.get(10)?,
        asr_language: row.get(11)?,
        refine_from_sample: row.get(13)?,
    })
}

fn segment_from_row(row: &Row<'_>) -> rusqlite::Result<RecorderSegment> {
    Ok(RecorderSegment {
        id: row.get(0)?,
        session_id: row.get(1)?,
        start_sample: row.get(2)?,
        end_sample: row.get(3)?,
        text: row.get(4)?,
        language: row.get(5)?,
    })
}

#[cfg(test)]
#[path = "recorder_store/tests.rs"]
mod tests;
