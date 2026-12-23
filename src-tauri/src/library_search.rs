//! Finds the items of one library whose text contains the query.

use crate::db;
use crate::error::Result;
use serde::Deserialize;
use std::path::Path;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
pub(crate) enum Library {
    Meeting,
    Streaming,
    Recorder,
}

impl Library {
    /// Rows of (item, text), those of one item together and in their order. A
    /// cleaned text counts as well: it is the one on the screen.
    fn texts_sql(self) -> &'static str {
        match self {
            Self::Meeting => "SELECT meeting_id, text FROM segments ORDER BY meeting_id, ordinal",
            Self::Streaming => {
                "SELECT id, text FROM (
                     SELECT session_id AS id, window_index AS position, text
                     FROM streaming_segments
                     UNION ALL SELECT session_id, -1, text FROM streaming_prettified
                 ) ORDER BY id, position"
            }
            Self::Recorder => {
                "SELECT id, text FROM (
                     SELECT session_id AS id, start_sample AS position, text
                     FROM recorder_segments
                     UNION ALL SELECT session_id, -1, text FROM recorder_polished
                 ) ORDER BY id, position"
            }
        }
    }
}

/// Matches may run over the end of a phrase. Case, `ё` and the kind of space do
/// not matter; `src/findText.ts` follows the same rules on the screen.
pub(crate) fn find_items(
    app_support_dir: &Path,
    library: Library,
    query: &str,
) -> Result<Vec<i64>> {
    let query = simplified(query);
    let connection = db::open(app_support_dir)?;
    let mut statement = connection.prepare(library.texts_sql())?;
    let mut rows = statement.query([])?;
    let mut found = Vec::new();
    let mut item: Option<(i64, String)> = None;
    while let Some(row) = rows.next()? {
        let id = row.get(0)?;
        let text = simplified(row.get_ref(1)?.as_str().unwrap_or_default());
        match &mut item {
            Some((current, whole)) if *current == id => {
                whole.push(' ');
                whole.push_str(&text);
            }
            _ => {
                found.extend(matching(item.take(), &query));
                item = Some((id, text));
            }
        }
    }
    found.extend(matching(item, &query));
    Ok(found)
}

fn matching(item: Option<(i64, String)>, query: &str) -> Option<i64> {
    item.filter(|(_, text)| !query.is_empty() && text.contains(query))
        .map(|(id, _)| id)
}

fn simplified(text: &str) -> String {
    let words: Vec<_> = text.split_whitespace().collect();
    words.join(" ").to_lowercase().replace('ё', "е")
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::store::{NewMeeting, NewSegment, Store};
    use crate::streaming_store::{NewStreamingSession, NewStreamingWindow, StreamingStore};

    fn transcription(store: &Store, texts: &[&str]) -> i64 {
        let meeting = store
            .create_meeting(NewMeeting {
                title: "Untitled".into(),
                source_path: None,
                source_name: None,
                created_at_ms: 1,
                duration_ms: None,
                language: "auto".into(),
                status: "finished".into(),
            })
            .unwrap();
        let segments: Vec<_> = (0_i64..)
            .zip(texts)
            .map(|(ordinal, text)| NewSegment {
                ordinal,
                start_ms: ordinal,
                end_ms: ordinal + 1,
                text: (*text).into(),
                speaker_id: None,
            })
            .collect();
        store.replace_segments(meeting.id, &segments).unwrap();
        meeting.id
    }

    #[test]
    fn a_query_finds_the_items_whose_text_has_it() {
        let dir = tempfile::tempdir().unwrap();
        let store = Store::open(dir.path()).unwrap();
        let plan = transcription(&store, &["Обсудим ещё раз", "бюджет  проекта."]);
        let lunch = transcription(&store, &["Lunch is at noon", "БЮДЖЕТ is fine"]);
        let find = |query| find_items(dir.path(), Library::Meeting, query).unwrap();

        assert_eq!(find("бюджет"), [plan, lunch]);
        assert_eq!(find("Еще раз"), [plan]);
        assert_eq!(find("раз бюджет проекта"), [plan]);
        assert_eq!(find("noon обсудим"), [] as [i64; 0]);
        assert_eq!(find("  "), [] as [i64; 0]);
        assert_eq!(find("100%"), [] as [i64; 0]);
    }

    #[test]
    fn a_cleaned_text_is_searched_too_and_other_libraries_are_not() {
        let dir = tempfile::tempdir().unwrap();
        let store = StreamingStore::open(dir.path()).unwrap();
        let session = store
            .create_session(NewStreamingSession {
                title: "Untitled".into(),
                created_at_ms: 1,
            })
            .unwrap();
        let phrase = NewStreamingWindow {
            window_index: 0,
            start_ms: 0,
            end_ms: 1,
            text: "um the roadmap".into(),
            language: "en".into(),
            outcome_ok: true,
        };
        store.append_window(session.id, &phrase, 2).unwrap();
        store
            .upsert_prettified(session.id, "The final roadmap")
            .unwrap();

        for query in ["um the", "final roadmap"] {
            assert_eq!(
                find_items(dir.path(), Library::Streaming, query).unwrap(),
                [session.id]
            );
            for other in [Library::Meeting, Library::Recorder] {
                assert!(find_items(dir.path(), other, query).unwrap().is_empty());
            }
        }
    }
}
