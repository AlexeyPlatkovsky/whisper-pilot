//! A live Meeting: its start, the worker that saves and shows each phrase, and
//! its end.

use super::super::live_capture::{self, OnPanic};
use crate::asr::AsrMode;
use crate::error::Result;
use crate::events::{
    StreamingErrorEvent, StreamingPartialEvent, StreamingSessionEndedEvent, StreamingSourcesEvent,
    StreamingWindowEvent,
};
use crate::live_capture::LiveCaptureSource;
use crate::model_claim::{ModelClaim, ModelUser};
use crate::speech_model::{self, SpeechModel};
use crate::state::{app_data_dir, now_ms, AppState};
use crate::streaming::{self, StreamingSessionSummaryDto};
use crate::streaming_audio::{self, CapturedAudioChunk, StreamingCaptureSpec};
use crate::streaming_session::{self, ResultReceiver, WindowResultKind};
use crate::streaming_store::{NewStreamingWindow, StreamingSessionId, StreamingStore};
use crate::transcribe::UNDETECTED_LANGUAGE;
use std::path::Path;
use std::sync::mpsc::{sync_channel, Receiver};
use tauri::{AppHandle, Emitter};

/// One minute of 100 ms chunks, 3.84 MB. The decoder may stand still for seconds
/// while a model loads or the local LLM uses the GPU.
const AUDIO_CHUNK_QUEUE_CAPACITY: usize = 600;

/// What a started capture hands to its workers.
struct OpenedCapture {
    summary: StreamingSessionSummaryDto,
    resume: streaming::StreamingResumeMetadata,
    spec: StreamingCaptureSpec,
    model: SpeechModel,
    samples: Receiver<CapturedAudioChunk>,
    failures: Receiver<String>,
}

/// Returns once the capture runs. Without an id it creates a new Meeting.
pub(super) async fn start(
    app: AppHandle,
    state: &AppState,
    session_id: Option<StreamingSessionId>,
) -> Result<StreamingSessionSummaryDto> {
    let app_support_dir = app_data_dir(&app)?;
    let claim = state.model_claims.claim(ModelUser::Meeting)?;
    let id = match session_id {
        Some(id) => id,
        None => streaming::create_streaming_session(&app_support_dir, now_ms()?)?,
    };
    let generation = live_capture::begin(&app, id, LiveCaptureSource::Streaming)?;
    let meeting = LiveMeeting {
        app: app.clone(),
        id,
        generation,
    };
    let opened = match open_capture(&app, state, &app_support_dir, id, generation).await {
        Ok(opened) => opened,
        Err(error) => {
            if let Err(status_error) = mark_stopped(&app_support_dir, id) {
                log::error!("Meeting {id}: its status could not be saved: {status_error}");
            }
            live_capture::abandon_start(&app, generation, &error);
            meeting.announce_end();
            return Err(error);
        }
    };

    let (results_tx, results_rx) = streaming_session::result_channel();
    let decoder = tauri::async_runtime::spawn_blocking(move || {
        streaming_session::run_windowed_decode_from(
            opened.model.session_decoder(),
            opened.samples,
            results_tx,
            opened.resume.next_window_index,
            opened.resume.last_persisted_end_ms,
        )
    });
    let worker = meeting.clone();
    tauri::async_runtime::spawn_blocking(move || {
        worker.run(&app_support_dir, results_rx, decoder, claim)
    });
    std::thread::spawn(move || {
        if let Ok(reason) = opened.failures.recv() {
            meeting.fail(&format!(
                "Meeting stopped because macOS ended the audio capture: {reason}"
            ));
        }
    });
    let _ = app.emit(
        "streaming_sources",
        StreamingSourcesEvent {
            session_id: id,
            mic: opened.spec.microphone,
            system_audio: opened.spec.system_audio,
        },
    );
    Ok(opened.summary)
}

async fn open_capture(
    app: &AppHandle,
    state: &AppState,
    app_support_dir: &Path,
    id: StreamingSessionId,
    generation: u64,
) -> Result<OpenedCapture> {
    let (summary, resume) = streaming::resume_streaming_session(app_support_dir, id, now_ms()?)?;
    let spec = streaming_audio::system_audio_capture_spec(crate::audio::SAMPLE_RATE)?;
    let selected = speech_model::selected_spec(app_support_dir, AsrMode::Streaming)?;
    let model = state
        .speech_model(app_support_dir.to_path_buf(), selected)
        .await?;
    live_capture::ensure_starting(app, generation)?;

    let (samples_tx, samples) = sync_channel(AUDIO_CHUNK_QUEUE_CAPACITY);
    let started = streaming_audio::StreamingSession::start(samples_tx, spec)?;
    let recorded_ms = resume.last_persisted_end_ms as i64;
    live_capture::install(app, generation, started.session, recorded_ms)?;
    Ok(OpenedCapture {
        summary,
        resume,
        spec,
        model,
        samples,
        failures: started.failures,
    })
}

/// Ends the audio; the worker saves what is left and finishes the Meeting.
pub(super) fn stop(app: &AppHandle) -> Result<()> {
    live_capture::stop(app, LiveCaptureSource::Streaming).map(drop)
}

fn mark_stopped(app_support_dir: &Path, id: StreamingSessionId) -> Result<()> {
    StreamingStore::open(app_support_dir)?.mark_stopped(id, now_ms()?)
}

#[derive(Clone)]
struct LiveMeeting {
    app: AppHandle,
    id: StreamingSessionId,
    generation: u64,
}

impl LiveMeeting {
    fn run(
        &self,
        app_support_dir: &Path,
        results: ResultReceiver,
        decoder: tauri::async_runtime::JoinHandle<()>,
        claim: ModelClaim,
    ) {
        let _guard = OnPanic(|| {
            let _ = mark_stopped(app_support_dir, self.id);
            self.fail("Meeting stopped because of an internal error.");
            self.announce_end();
        });
        let mut is_clean = true;
        let mut fail = |message: &str| {
            is_clean = false;
            self.fail(message);
        };
        let saved = StreamingStore::open(app_support_dir)
            .and_then(|store| self.save_results(&store, &results));
        if let Err(error) = saved {
            log::error!("Meeting {}: the text could not be saved: {error}", self.id);
            fail("Meeting stopped because its text could not be saved.");
        }
        if let Some(error) = results.terminal_error() {
            fail(error.message());
        }
        // After a failure the decoder may still have a backlog. Without a
        // receiver it ends at its next result.
        drop(results);
        // A decoder that panicked looks like one that has finished.
        if let Err(error) = tauri::async_runtime::block_on(decoder) {
            log::error!("Meeting {}: the decoder stopped: {error}", self.id);
            fail("Meeting stopped because speech recognition failed.");
        }
        if let Err(error) = mark_stopped(app_support_dir, self.id) {
            log::error!("Meeting {}: its end could not be saved: {error}", self.id);
            fail("Meeting stopped, but its final status could not be saved.");
        }
        if is_clean {
            live_capture::finish(&self.app, self.generation);
        }
        drop(claim);
        self.announce_end();
    }

    /// Only now the stored status is final.
    fn announce_end(&self) {
        self.emit(
            "streaming_session_ended",
            StreamingSessionEndedEvent {
                session_id: self.id,
            },
        );
    }

    /// Runs until the decoder has no more results. Each phrase is saved before
    /// it is shown, so a crash loses only the one that is being decoded.
    fn save_results(&self, store: &StreamingStore, results: &ResultReceiver) -> Result<()> {
        while let Ok(result) = results.recv() {
            let (text, language, outcome_ok) = match &result.outcome {
                Ok(transcription) => (transcription.text(), transcription.language.clone(), true),
                Err(error) => {
                    log::warn!(
                        "Meeting {}: phrase {} is lost: {error}",
                        self.id,
                        result.window_index
                    );
                    (String::new(), UNDETECTED_LANGUAGE.to_string(), false)
                }
            };
            match (result.kind, &result.outcome) {
                (WindowResultKind::Partial, _) => {
                    self.emit(
                        "streaming_partial",
                        StreamingPartialEvent {
                            session_id: self.id,
                            text,
                        },
                    );
                    continue;
                }
                (WindowResultKind::Gap, Err(error)) => self.report(error.to_string()),
                _ => {}
            }
            let (start_ms, end_ms) = (result.start_ms as i64, result.end_ms as i64);
            let window = NewStreamingWindow {
                window_index: result.window_index as i64,
                start_ms,
                end_ms,
                text,
                language,
                outcome_ok,
            };
            store.append_window(self.id, &window, now_ms()?)?;
            self.emit(
                "streaming_window",
                StreamingWindowEvent {
                    session_id: self.id,
                    window_index: window.window_index,
                    start_ms,
                    end_ms,
                    text: window.text,
                    language: window.language,
                    outcome_ok,
                },
            );
        }
        Ok(())
    }

    /// Ends the capture and tells the user why.
    fn fail(&self, message: &str) {
        log::error!("Meeting {}: {message}", self.id);
        self.report(message.to_string());
        live_capture::fail(&self.app, self.generation, message);
    }

    fn report(&self, message: String) {
        self.emit(
            "streaming_error",
            StreamingErrorEvent {
                session_id: self.id,
                message,
            },
        );
    }

    fn emit(&self, event: &str, payload: impl serde::Serialize + Clone) {
        let _ = self.app.emit(event, payload);
    }
}

#[cfg(test)]
mod tests {
    use super::AUDIO_CHUNK_QUEUE_CAPACITY;
    use crate::streaming_audio::{try_send_drop_newest, CapturedAudioChunk, QueueSendOutcome};

    #[test]
    fn local_audio_queue_holds_sixty_seconds_then_drops_the_next_100ms_chunk() {
        let (sender, _receiver) = std::sync::mpsc::sync_channel(AUDIO_CHUNK_QUEUE_CAPACITY);

        for chunk_index in 0..AUDIO_CHUNK_QUEUE_CAPACITY as u64 {
            assert_eq!(
                try_send_drop_newest(
                    &sender,
                    CapturedAudioChunk {
                        start_sample: chunk_index * 1_600,
                        captured_end_sample: (chunk_index + 1) * 1_600,
                        samples: vec![0.0; 1_600],
                    },
                ),
                QueueSendOutcome::Sent,
                "100ms chunk {chunk_index} must survive the bounded local decode backlog",
            );
        }

        let overflow_index = AUDIO_CHUNK_QUEUE_CAPACITY as u64;
        assert_eq!(
            try_send_drop_newest(
                &sender,
                CapturedAudioChunk {
                    start_sample: overflow_index * 1_600,
                    captured_end_sample: (overflow_index + 1) * 1_600,
                    samples: vec![0.0; 1_600],
                },
            ),
            QueueSendOutcome::DroppedNewest,
        );
    }
}
