//! Names the user gave to the speakers of a transcription.
//!
//! Diarization numbers speakers anew on every run, so names belong to one
//! order of turns. They are stored with it and apply only while it is the
//! same: editing text keeps them, another result of diarization does not.

use super::*;
use std::collections::BTreeMap;

pub type SpeakerNames = BTreeMap<i64, String>;

pub(super) const SCHEMA: &str = r#"
CREATE TABLE IF NOT EXISTS speaker_names (
    meeting_id INTEGER PRIMARY KEY REFERENCES meetings(id) ON DELETE CASCADE,
    turns TEXT NOT NULL,
    names TEXT NOT NULL
);
"#;

impl Store {
    pub fn speaker_names(&self, meeting_id: MeetingId) -> Result<SpeakerNames> {
        let connection = self.connection()?;
        let turns = speaker_turns(&connection, meeting_id)?;
        names_for(&connection, meeting_id, &turns)
    }

    /// An empty name returns the speaker to its number.
    pub fn name_speaker(&self, meeting_id: MeetingId, speaker_id: i64, name: &str) -> Result<()> {
        let mut connection = self.connection()?;
        let transaction = connection.transaction().map_err(store_error)?;
        let turns = speaker_turns(&transaction, meeting_id)?;
        if !turns.contains(&Some(speaker_id)) {
            return Err(AppError::Store(format!(
                "speaker {speaker_id} of transcription {meeting_id} was not found"
            )));
        }
        let mut names = names_for(&transaction, meeting_id, &turns)?;
        if name.is_empty() {
            names.remove(&speaker_id);
        } else {
            names.insert(speaker_id, name.to_string());
        }
        transaction
            .execute(
                "INSERT INTO speaker_names (meeting_id, turns, names) VALUES (?1, ?2, ?3)
                 ON CONFLICT(meeting_id) DO UPDATE SET turns = excluded.turns, names = excluded.names",
                params![meeting_id, json(&turns)?, json(&names)?],
            )
            .map_err(store_error)?;
        transaction.commit().map_err(store_error)
    }
}

fn names_for(
    connection: &Connection,
    meeting_id: MeetingId,
    turns: &[Option<i64>],
) -> Result<SpeakerNames> {
    let names: Option<String> = connection
        .query_row(
            "SELECT names FROM speaker_names WHERE meeting_id = ?1 AND turns = ?2",
            params![meeting_id, json(&turns)?],
            |row| row.get(0),
        )
        .optional()
        .map_err(store_error)?;
    names.map_or_else(
        || Ok(SpeakerNames::new()),
        |names| serde_json::from_str(&names).map_err(|error| AppError::Store(error.to_string())),
    )
}

/// Who speaks after whom. Consecutive segments of one speaker are one turn.
fn speaker_turns(connection: &Connection, meeting_id: MeetingId) -> Result<Vec<Option<i64>>> {
    let mut turns = connection
        .prepare("SELECT speaker_id FROM segments WHERE meeting_id = ?1 ORDER BY ordinal")
        .and_then(|mut statement| {
            statement
                .query_map(params![meeting_id], |row| row.get(0))?
                .collect::<rusqlite::Result<Vec<Option<i64>>>>()
        })
        .map_err(store_error)?;
    turns.dedup();
    Ok(turns)
}

fn json<T: serde::Serialize>(value: &T) -> Result<String> {
    serde_json::to_string(value).map_err(|error| AppError::Store(error.to_string()))
}
