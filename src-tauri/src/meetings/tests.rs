use super::*;
use crate::error::AppError;
use crate::store::{NewMeeting, Store};

fn meeting(title: &str, created_at_ms: i64) -> NewMeeting {
    NewMeeting {
        title: title.to_string(),
        source_path: Some(format!("/recordings/{title}.m4a")),
        source_name: Some(format!("{title}.m4a")),
        created_at_ms,
        duration_ms: Some(1_000),
        language: "ru".to_string(),
        status: "finished".to_string(),
    }
}

fn dto(start_ms: i64, end_ms: i64, text: &str, speaker_id: Option<i64>) -> SegmentDto {
    SegmentDto {
        start_ms,
        end_ms,
        text: text.to_string(),
        speaker_id,
    }
}

#[test]
fn given_saved_meetings_when_listed_and_opened_then_newest_summary_and_full_record_return() {
    let temp = tempfile::tempdir().expect("temporary app-support directory");
    let store = Store::open(temp.path()).expect("open store");
    let older = store
        .create_meeting(meeting("Older", 1))
        .expect("create older");
    let newest = store
        .create_meeting(meeting("Newest", 2))
        .expect("create newest");
    store
        .replace_segments(
            newest.id,
            &[NewSegment {
                ordinal: 0,
                start_ms: 0,
                end_ms: 1_000,
                text: "Saved transcript".to_string(),
                speaker_id: Some(2),
            }],
        )
        .expect("save segment");

    let summaries = list_meetings(temp.path()).expect("list meetings");
    let opened = open_meeting(temp.path(), newest.id).expect("open newest");

    assert_eq!(
        summaries
            .into_iter()
            .map(|summary| summary.id)
            .collect::<Vec<_>>(),
        vec![newest.id, older.id]
    );
    assert_eq!(opened.title, "Newest");
    assert_eq!(opened.source_name.as_deref(), Some("Newest.m4a"));
    assert_eq!(opened.segments[0].text, "Saved transcript");
}

#[test]
fn given_empty_library_when_creating_then_new_meeting_has_no_files_and_no_segments() {
    let temp = tempfile::tempdir().expect("temporary app-support directory");

    let created = create_empty_meeting(temp.path(), 123).expect("create meeting");

    assert_eq!(created.title, "New Transcription");
    assert_eq!(created.status, "no_files");
    assert_eq!(created.source_path, None);
    assert!(created.segments.is_empty());
}

#[test]
fn given_a_new_meeting_when_created_then_its_language_is_undetected_not_forced_russian() {
    let temp = tempfile::tempdir().expect("temporary app-support directory");

    let created = create_empty_meeting(temp.path(), 123).expect("create meeting");

    // Nothing has been decoded yet, so the row must not claim a language.
    // Stamping "ru" here is what forced whisper into Russian on English
    // audio and produced a transcript of hallucinated subtitle credits.
    // Asserted as a literal, not via the production constant, so changing
    // that constant cannot silently move this contract.
    assert_eq!(created.language, "auto");
}

#[test]
fn given_unknown_id_when_opening_then_typed_store_error_is_returned() {
    let temp = tempfile::tempdir().expect("temporary app-support directory");

    let error = open_meeting(temp.path(), 999).expect_err("unknown meeting must fail");

    assert!(matches!(error, AppError::Store(_)));
}

#[test]
fn given_empty_meeting_when_source_attached_then_it_is_ready_with_a_derived_name() {
    let temp = tempfile::tempdir().expect("temporary app-support directory");

    let created = create_empty_meeting(temp.path(), 1).expect("create meeting");
    let attached = set_meeting_source(
        temp.path(),
        created.id,
        Some("/recordings/Weekly sync.m4a".to_string()),
    )
    .expect("attach source");

    assert_eq!(attached.status, "ready");
    assert_eq!(
        attached.source_path.as_deref(),
        Some("/recordings/Weekly sync.m4a")
    );
    assert_eq!(attached.source_name.as_deref(), Some("Weekly sync.m4a"));
    assert_eq!(attached.title, "Weekly sync");
    assert!(attached.segments.is_empty());

    let another = set_meeting_source(
        temp.path(),
        created.id,
        Some("/recordings/Other.m4a".into()),
    )
    .unwrap();
    assert_eq!(another.title, "Weekly sync");
}

#[test]
fn given_transcribed_meeting_when_source_replaced_then_transcript_is_discarded() {
    let temp = tempfile::tempdir().expect("temporary app-support directory");
    let created = create_empty_meeting(temp.path(), 1).expect("create meeting");
    set_meeting_source(temp.path(), created.id, Some("/a.m4a".to_string())).expect("attach source");
    save_transcript(
        temp.path(),
        created.id,
        vec![dto(0, 2_000, "Saved", Some(1))],
        Some(2_000),
        "en".to_string(),
    )
    .expect("save transcript");

    // Attaching a different file drops the prior transcript and duration.
    let replaced = set_meeting_source(temp.path(), created.id, Some("/b.m4a".to_string()))
        .expect("replace source");
    assert_eq!(replaced.status, "ready");
    assert_eq!(replaced.source_name.as_deref(), Some("b.m4a"));
    assert!(replaced.segments.is_empty());
    assert_eq!(replaced.duration_ms, None);

    // The detected language went with the discarded transcript.
    assert_eq!(replaced.language, "auto");

    // Nothing was derived from the new file yet, so detaching it leaves an
    // empty meeting.
    let cleared = set_meeting_source(temp.path(), created.id, None).expect("clear source");
    assert_eq!(cleared.status, "no_files");
    assert_eq!(cleared.source_path, None);
    assert_eq!(cleared.source_name, None);
    assert!(cleared.segments.is_empty());
}

#[test]
fn detaching_the_source_keeps_the_transcript_and_its_mfu() {
    let temp = tempfile::tempdir().expect("temporary app-support directory");
    let id = create_empty_meeting(temp.path(), 1)
        .expect("create meeting")
        .id;
    set_meeting_source(temp.path(), id, Some("/a.m4a".to_string())).expect("attach source");
    save_transcript(
        temp.path(),
        id,
        vec![dto(0, 2_000, "Saved", Some(1))],
        Some(2_000),
        "en".to_string(),
    )
    .expect("save transcript");
    update_mfu(
        temp.path(),
        MeetingMfu {
            meeting_id: id,
            summary: "Summary".into(),
            decisions: String::new(),
            action_items: String::new(),
            open_questions: String::new(),
            participants: String::new(),
        },
    )
    .expect("save mfu");

    set_meeting_source(temp.path(), id, None).expect("detach source");

    let reopened = open_meeting(temp.path(), id).expect("reopen");
    assert_eq!(reopened.source_path, None);
    assert_eq!(reopened.source_name, None);
    assert!(!reopened.source_missing);
    assert_eq!(reopened.status, "finished");
    assert_eq!(reopened.duration_ms, Some(2_000));
    assert_eq!(reopened.language, "en");
    assert_eq!(reopened.segments.len(), 1);
    assert!(reopened.mfu.is_some());
}

#[test]
fn given_attached_meeting_when_transcript_saved_then_it_is_finished_and_reopens_with_segments() {
    let temp = tempfile::tempdir().expect("temporary app-support directory");
    let created = create_empty_meeting(temp.path(), 1).expect("create meeting");
    set_meeting_source(temp.path(), created.id, Some("/talk.m4a".to_string()))
        .expect("attach source");

    let saved = save_transcript(
        temp.path(),
        created.id,
        vec![
            dto(0, 1_000, "First", Some(1)),
            dto(1_000, 3_500, "Second", None),
        ],
        Some(3_500),
        "en".to_string(),
    )
    .expect("save transcript");

    assert_eq!(saved.status, "finished");
    assert_eq!(saved.duration_ms, Some(3_500));
    let reopened = open_meeting(temp.path(), created.id).expect("reopen meeting");
    assert_eq!(
        reopened
            .segments
            .iter()
            .map(|segment| segment.text.as_str())
            .collect::<Vec<_>>(),
        vec!["First", "Second"]
    );
    assert_eq!(reopened.status, "finished");
}

#[test]
fn clearing_content_keeps_the_source_and_resets_transcript_mfu_and_metadata() {
    let temp = tempfile::tempdir().expect("temporary app-support directory");
    let created = create_empty_meeting(temp.path(), 1).expect("create meeting");
    set_meeting_source(temp.path(), created.id, Some("/talk.m4a".to_string()))
        .expect("attach source");
    save_transcript(
        temp.path(),
        created.id,
        vec![dto(0, 2_000, "Saved transcript.", Some(1))],
        Some(2_000),
        "en".to_string(),
    )
    .expect("save transcript");
    update_mfu(
        temp.path(),
        MeetingMfu {
            meeting_id: created.id,
            summary: "Summary".to_string(),
            decisions: String::new(),
            action_items: String::new(),
            open_questions: String::new(),
            participants: String::new(),
        },
    )
    .expect("save mfu");

    let cleared = clear_meeting(temp.path(), created.id).expect("clear meeting");

    assert_eq!(cleared.source_path.as_deref(), Some("/talk.m4a"));
    assert_eq!(cleared.source_name.as_deref(), Some("talk.m4a"));
    assert_eq!(cleared.status, "ready");
    assert_eq!(cleared.duration_ms, None);
    assert_eq!(cleared.language, crate::transcribe::UNDETECTED_LANGUAGE);
    assert!(cleared.segments.is_empty());
    assert_eq!(cleared.mfu, None);
}

#[test]
fn given_consecutive_same_speaker_segments_when_saved_then_display_coalesces_but_stored_rows_stay_fine_grained(
) {
    let temp = tempfile::tempdir().expect("temporary app-support directory");
    let created = create_empty_meeting(temp.path(), 1).expect("create meeting");
    set_meeting_source(temp.path(), created.id, Some("/talk.m4a".to_string()))
        .expect("attach source");

    let saved = save_transcript(
        temp.path(),
        created.id,
        vec![
            dto(0, 1_000, "Hello", Some(1)),
            dto(1_000, 2_000, "there", Some(1)),
        ],
        Some(2_000),
        "en".to_string(),
    )
    .expect("save transcript");

    assert_eq!(saved.segments, vec![dto(0, 2_000, "Hello there", Some(1))]);

    let stored = Store::open(temp.path())
        .expect("open store")
        .list_segments(created.id)
        .expect("list stored segments");
    assert_eq!(stored.len(), 2, "underlying rows must stay fine-grained");
    assert_eq!(stored[0].text, "Hello");
    assert_eq!(stored[1].text, "there");

    let reopened = open_meeting(temp.path(), created.id).expect("reopen meeting");
    assert_eq!(
        reopened.segments,
        vec![dto(0, 2_000, "Hello there", Some(1))]
    );
}

#[test]
fn given_a_completed_transcription_when_saved_then_the_detected_language_is_persisted() {
    let temp = tempfile::tempdir().expect("temporary app-support directory");
    let created = create_empty_meeting(temp.path(), 1).expect("create meeting");
    set_meeting_source(temp.path(), created.id, Some("/standup.mp4".to_string()))
        .expect("attach source");

    let saved = save_transcript(
        temp.path(),
        created.id,
        vec![dto(0, 1_400, "Uh, your presenter now.", None)],
        Some(1_400),
        "en".to_string(),
    )
    .expect("save transcript");

    assert_eq!(saved.language, "en");
    assert_eq!(
        open_meeting(temp.path(), created.id)
            .expect("reopen meeting")
            .language,
        "en"
    );
}

#[test]
fn saving_a_transcript_is_atomic_when_writing_its_finished_metadata_fails() {
    let temp = tempfile::tempdir().expect("temporary app-support directory");
    let created = create_empty_meeting(temp.path(), 1).expect("create meeting");
    set_meeting_source(temp.path(), created.id, Some("/talk.m4a".to_string()))
        .expect("attach source");
    save_transcript(
        temp.path(),
        created.id,
        vec![dto(0, 1_000, "Previously committed", None)],
        Some(1_000),
        "en".to_string(),
    )
    .expect("save initial transcript");

    let connection = rusqlite::Connection::open(crate::store::shared_database_path(temp.path()))
        .expect("open test database connection");
    connection
        .execute_batch(
            "CREATE TRIGGER reject_finished_metadata
                 BEFORE UPDATE OF status ON meetings
                 WHEN NEW.status = 'finished'
                 BEGIN
                     SELECT RAISE(ABORT, 'injected metadata failure');
                 END;",
        )
        .expect("install metadata failure trigger");

    let failure = save_transcript(
        temp.path(),
        created.id,
        vec![dto(0, 2_000, "Must not replace committed transcript", None)],
        Some(2_000),
        "ru".to_string(),
    );

    assert!(failure.is_err(), "the injected metadata write must fail");
    let reopened = open_meeting(temp.path(), created.id).expect("reopen meeting");
    assert_eq!(
        reopened.segments,
        vec![dto(0, 1_000, "Previously committed", None)],
        "a failed metadata update must roll back the segment replacement too"
    );
    assert_eq!(reopened.duration_ms, Some(1_000));
    assert_eq!(reopened.language, "en");
    assert_eq!(reopened.status, "finished");
}

#[test]
fn given_a_legacy_russian_row_when_re_transcribed_then_the_detected_language_replaces_it() {
    let temp = tempfile::tempdir().expect("temporary app-support directory");
    let store = Store::open(temp.path()).expect("open store");
    // A row stamped "ru" by the old hardcoded default, never a user choice.
    let legacy = store
        .create_meeting(meeting("Legacy", 1))
        .expect("create legacy meeting");
    assert_eq!(legacy.language, "ru");

    let saved = save_transcript(
        temp.path(),
        legacy.id,
        vec![dto(0, 1_000, "Okay, let's start from today.", None)],
        Some(1_000),
        "en".to_string(),
    )
    .expect("save transcript");

    // The stored value is an output, never fed back in as a decode input,
    // so no migration is needed to unstick a legacy row.
    assert_eq!(saved.language, "en");
}

#[test]
fn given_unknown_id_when_setting_source_or_saving_transcript_then_typed_error_returns() {
    let temp = tempfile::tempdir().expect("temporary app-support directory");

    assert!(matches!(
        set_meeting_source(temp.path(), 999, Some("/x.m4a".to_string())),
        Err(AppError::Store(_))
    ));
    assert!(matches!(
        save_transcript(temp.path(), 999, Vec::new(), None, "en".to_string()),
        Err(AppError::Store(_))
    ));
}

#[test]
fn given_saved_meeting_when_renamed_then_trimmed_title_is_persisted() {
    let temp = tempfile::tempdir().expect("temporary app-support directory");
    let store = Store::open(temp.path()).expect("open store");
    let saved = store
        .create_meeting(meeting("Original", 1))
        .expect("create meeting");

    let renamed = rename_meeting(temp.path(), saved.id, "  Roadmap review  ".to_string())
        .expect("rename meeting");

    assert_eq!(renamed.title, "Roadmap review");
    assert_eq!(
        open_meeting(temp.path(), saved.id)
            .expect("open renamed meeting")
            .title,
        "Roadmap review"
    );
}

#[test]
fn ep_bva_rename_rejects_blank_overlong_and_unknown_meetings() {
    let temp = tempfile::tempdir().expect("temporary app-support directory");
    let store = Store::open(temp.path()).expect("open store");
    let saved = store
        .create_meeting(meeting("Original", 1))
        .expect("create meeting");

    for title in ["   ".to_string(), "a".repeat(121)] {
        assert!(matches!(
            rename_meeting(temp.path(), saved.id, title),
            Err(AppError::Store(_))
        ));
    }
    assert!(matches!(
        rename_meeting(temp.path(), 999, "Valid title".to_string()),
        Err(AppError::Store(_))
    ));
    assert_eq!(
        open_meeting(temp.path(), saved.id)
            .expect("open unchanged meeting")
            .title,
        "Original"
    );
}

#[test]
fn given_saved_meeting_when_deleted_then_it_cannot_be_opened_or_deleted_again() {
    let temp = tempfile::tempdir().expect("temporary app-support directory");
    let store = Store::open(temp.path()).expect("open store");
    let saved = store
        .create_meeting(meeting("Disposable", 1))
        .expect("create meeting");

    delete_meeting(temp.path(), saved.id).expect("delete meeting");

    assert!(matches!(
        open_meeting(temp.path(), saved.id),
        Err(AppError::Store(_))
    ));
    assert!(matches!(
        delete_meeting(temp.path(), saved.id),
        Err(AppError::Store(_))
    ));
}

#[test]
fn given_saved_transcript_when_a_segment_is_edited_then_the_new_text_persists_and_reopens() {
    let temp = tempfile::tempdir().expect("temporary app-support directory");
    let created = create_empty_meeting(temp.path(), 1).expect("create meeting");
    set_meeting_source(temp.path(), created.id, Some("/talk.m4a".to_string()))
        .expect("attach source");
    save_transcript(
        temp.path(),
        created.id,
        vec![
            dto(0, 1_000, "Hello", Some(1)),
            dto(2_000, 3_000, "World", Some(2)),
        ],
        Some(3_000),
        "en".to_string(),
    )
    .expect("save transcript");

    let updated =
        update_segment(temp.path(), created.id, 0, "Hi there".to_string()).expect("update segment");

    assert_eq!(updated.segments[0].text, "Hi there");
    assert_eq!(updated.segments[1].text, "World");

    let reopened = open_meeting(temp.path(), created.id).expect("reopen meeting");
    assert_eq!(reopened.segments[0].text, "Hi there");
}

#[test]
fn given_coalesced_segments_when_the_merged_block_is_edited_then_only_that_block_becomes_one_row() {
    let temp = tempfile::tempdir().expect("temporary app-support directory");
    let created = create_empty_meeting(temp.path(), 1).expect("create meeting");
    set_meeting_source(temp.path(), created.id, Some("/talk.m4a".to_string()))
        .expect("attach source");
    save_transcript(
        temp.path(),
        created.id,
        vec![
            dto(0, 1_000, "Hello", Some(1)),
            dto(1_000, 2_000, "there", Some(1)),
            dto(2_000, 3_000, "Good", Some(2)),
            dto(3_000, 4_000, "morning", Some(2)),
        ],
        Some(4_000),
        "en".to_string(),
    )
    .expect("save transcript");

    let updated =
        update_segment(temp.path(), created.id, 0, "Hi all".to_string()).expect("update segment");
    assert_eq!(
        updated.segments,
        vec![
            dto(0, 2_000, "Hi all", Some(1)),
            dto(2_000, 4_000, "Good morning", Some(2)),
        ]
    );

    assert_eq!(
        list_transcript_phrases(temp.path(), created.id).unwrap(),
        vec![
            dto(0, 2_000, "Hi all", Some(1)),
            dto(2_000, 3_000, "Good", Some(2)),
            dto(3_000, 4_000, "morning", Some(2)),
        ]
    );
}

#[test]
fn given_an_out_of_range_index_or_unknown_meeting_when_a_segment_is_edited_then_a_typed_error_returns(
) {
    let temp = tempfile::tempdir().expect("temporary app-support directory");
    let created = create_empty_meeting(temp.path(), 1).expect("create meeting");
    set_meeting_source(temp.path(), created.id, Some("/talk.m4a".to_string()))
        .expect("attach source");
    save_transcript(
        temp.path(),
        created.id,
        vec![dto(0, 1_000, "Hello", Some(1))],
        Some(1_000),
        "en".to_string(),
    )
    .expect("save transcript");

    assert!(matches!(
        update_segment(temp.path(), created.id, 5, "x".to_string()),
        Err(AppError::Store(_))
    ));
    assert!(matches!(
        update_segment(temp.path(), 999_999, 0, "x".to_string()),
        Err(AppError::Store(_))
    ));
}

#[test]
fn given_a_meeting_when_notes_are_edited_then_they_persist_and_reopen() {
    let temp = tempfile::tempdir().expect("temporary app-support directory");
    let created = create_empty_meeting(temp.path(), 1).expect("create meeting");

    let mfu = MeetingMfu {
        meeting_id: created.id,
        summary: "Summary".to_string(),
        decisions: "Decided X".to_string(),
        action_items: "Do Y".to_string(),
        open_questions: "".to_string(),
        participants: "Alice, Bob".to_string(),
    };
    let updated = update_mfu(temp.path(), mfu.clone()).expect("update mfu");
    assert_eq!(updated.mfu, Some(mfu.clone()));

    let reopened = open_meeting(temp.path(), created.id).expect("reopen meeting");
    assert_eq!(reopened.mfu, Some(mfu));
}

#[test]
fn given_an_unknown_meeting_when_notes_are_edited_then_a_typed_error_returns() {
    let temp = tempfile::tempdir().expect("temporary app-support directory");
    let mfu = MeetingMfu {
        meeting_id: 999_999,
        summary: String::new(),
        decisions: String::new(),
        action_items: String::new(),
        open_questions: String::new(),
        participants: String::new(),
    };
    assert!(matches!(
        update_mfu(temp.path(), mfu),
        Err(AppError::Store(_))
    ));
}

#[test]
fn given_no_source_when_opened_then_source_missing_is_false() {
    let temp = tempfile::tempdir().expect("temporary app-support directory");
    let created = create_empty_meeting(temp.path(), 1).expect("create meeting");

    assert!(!created.source_missing);
    let reopened = open_meeting(temp.path(), created.id).expect("reopen meeting");
    assert!(!reopened.source_missing);
}

#[test]
fn given_an_existing_source_file_when_opened_then_source_missing_is_false() {
    let temp = tempfile::tempdir().expect("temporary app-support directory");
    let source = temp.path().join("talk.m4a");
    std::fs::write(&source, b"fake audio").expect("write fake source file");
    let created = create_empty_meeting(temp.path(), 1).expect("create meeting");

    let attached = set_meeting_source(
        temp.path(),
        created.id,
        Some(source.to_string_lossy().to_string()),
    )
    .expect("attach source");

    assert!(!attached.source_missing);
}

#[test]
fn given_a_source_file_removed_after_attaching_when_reopened_then_source_missing_is_true() {
    let temp = tempfile::tempdir().expect("temporary app-support directory");
    let source = temp.path().join("talk.m4a");
    std::fs::write(&source, b"fake audio").expect("write fake source file");
    let created = create_empty_meeting(temp.path(), 1).expect("create meeting");
    set_meeting_source(
        temp.path(),
        created.id,
        Some(source.to_string_lossy().to_string()),
    )
    .expect("attach source");

    std::fs::remove_file(&source).expect("remove source file");

    let reopened = open_meeting(temp.path(), created.id).expect("reopen meeting");
    assert!(reopened.source_missing);
    // Transcript/mfu access is unaffected — this only gates re-transcribing.
    assert_eq!(reopened.status, "ready");
}

#[test]
fn given_an_undiarized_transcript_when_diarized_then_speaker_ids_are_assigned_and_text_is_unchanged(
) {
    let temp = tempfile::tempdir().expect("temporary app-support directory");
    let created = create_empty_meeting(temp.path(), 1).expect("create meeting");
    set_meeting_source(temp.path(), created.id, Some("/talk.m4a".to_string()))
        .expect("attach source");
    save_transcript(
        temp.path(),
        created.id,
        vec![
            dto(0, 1_000, "Hello", None),
            dto(1_000, 2_000, "World", None),
        ],
        Some(2_000),
        "en".to_string(),
    )
    .expect("save transcript");

    let turns = [
        SpeakerTurn {
            start_ms: 0,
            end_ms: 1_000,
            speaker: 1,
        },
        SpeakerTurn {
            start_ms: 1_000,
            end_ms: 2_000,
            speaker: 2,
        },
    ];
    let diarized =
        diarize_meeting_segments(temp.path(), created.id, &turns).expect("diarize meeting");

    assert_eq!(diarized.segments[0].text, "Hello");
    assert_eq!(diarized.segments[0].speaker_id, Some(1));
    assert_eq!(diarized.segments[1].text, "World");
    assert_eq!(diarized.segments[1].speaker_id, Some(2));

    let reopened = open_meeting(temp.path(), created.id).expect("reopen meeting");
    assert_eq!(reopened.segments, diarized.segments);
}

#[test]
fn given_an_unknown_meeting_when_diarized_then_a_typed_error_returns() {
    let temp = tempfile::tempdir().expect("temporary app-support directory");

    assert!(matches!(
        diarize_meeting_segments(temp.path(), 999_999, &[]),
        Err(AppError::Store(_))
    ));
}

#[test]
fn given_empty_turns_when_diarized_then_segments_are_left_speakerless() {
    let temp = tempfile::tempdir().expect("temporary app-support directory");
    let created = create_empty_meeting(temp.path(), 1).expect("create meeting");
    set_meeting_source(temp.path(), created.id, Some("/talk.m4a".to_string()))
        .expect("attach source");
    save_transcript(
        temp.path(),
        created.id,
        vec![dto(0, 1_000, "Hello", None)],
        Some(1_000),
        "en".to_string(),
    )
    .expect("save transcript");

    let diarized = diarize_meeting_segments(temp.path(), created.id, &[]).expect("diarize meeting");

    assert_eq!(diarized.segments[0].speaker_id, None);
}

#[test]
fn an_mfu_is_dropped_only_when_the_transcript_it_summarised_changes() {
    let temp = tempfile::tempdir().expect("temporary app-support directory");
    let id = create_empty_meeting(temp.path(), 1)
        .expect("create meeting")
        .id;
    let save = |text: &str, speaker: Option<i64>| {
        let segments = vec![dto(0, 2_000, text, speaker)];
        save_transcript(temp.path(), id, segments, Some(2_000), "en".to_string())
            .expect("save transcript")
    };
    let craft = || {
        let mfu = MeetingMfu {
            meeting_id: id,
            summary: "About the first take".to_string(),
            decisions: String::new(),
            action_items: String::new(),
            open_questions: String::new(),
            participants: String::new(),
        };
        update_mfu(temp.path(), mfu).expect("save mfu");
    };

    save("First take", None);
    craft();
    // The second save of one run only adds speaker ids.
    assert!(save("First take", Some(1)).mfu.is_some());
    assert!(save("Second take", None).mfu.is_none());

    craft();
    let replaced =
        set_meeting_source(temp.path(), id, Some("/b.m4a".to_string())).expect("replace source");
    assert!(replaced.mfu.is_none());
}

fn two_speakers(directory: &std::path::Path) -> MeetingId {
    let id = create_empty_meeting(directory, 1).unwrap().id;
    let segments = vec![dto(0, 1, "Hi", Some(0)), dto(1, 2, "Hello", Some(1))];
    save_transcript(directory, id, segments, Some(2), "en".into()).unwrap();
    id
}

#[test]
fn speaker_names_outlive_text_edits_and_a_repeated_run_with_the_same_turns() {
    let directory = tempfile::tempdir().unwrap();
    let path = directory.path();
    let id = two_speakers(path);

    let named = name_speaker(path, id, 1, " Anna ").unwrap();
    assert_eq!(named.speaker_names, [(1, "Anna".to_string())].into());
    let edited = update_segment(path, id, 0, "Hi all".into()).unwrap();
    assert_eq!(edited.speaker_names, named.speaker_names);

    // A new run first saves the text alone, then the speakers.
    let plain = vec![dto(0, 1, "Hi", None), dto(1, 2, "Hello", None)];
    let plain = save_transcript(path, id, plain, Some(2), "en".into()).unwrap();
    assert!(plain.speaker_names.is_empty());
    let segments = vec![dto(0, 1, "Hi!", Some(0)), dto(1, 2, "Hello!", Some(1))];
    let repeated = save_transcript(path, id, segments, Some(2), "en".into()).unwrap();
    assert_eq!(repeated.speaker_names, named.speaker_names);

    assert!(name_speaker(path, id, 1, "")
        .unwrap()
        .speaker_names
        .is_empty());
}

#[test]
fn speaker_names_do_not_pass_to_other_speakers() {
    let directory = tempfile::tempdir().unwrap();
    let path = directory.path();
    let id = two_speakers(path);
    assert!(name_speaker(path, id, 7, "Nobody").is_err());
    assert!(name_speaker(path, id, 0, &"a".repeat(121)).is_err());
    name_speaker(path, id, 0, "Anna").unwrap();

    let other_turns = vec![dto(0, 1, "Hello", Some(1)), dto(1, 2, "Hi", Some(0))];
    let rerun = save_transcript(path, id, other_turns, Some(2), "en".into()).unwrap();
    assert!(rerun.speaker_names.is_empty());
    name_speaker(path, id, 0, "Boris").unwrap();

    set_meeting_source(path, id, Some("/another.m4a".into())).unwrap();
    let segments = vec![dto(0, 1, "Hey", Some(1)), dto(1, 2, "Yo", Some(0))];
    let replaced = save_transcript(path, id, segments, Some(2), "en".into()).unwrap();
    assert!(replaced.speaker_names.is_empty());
}
