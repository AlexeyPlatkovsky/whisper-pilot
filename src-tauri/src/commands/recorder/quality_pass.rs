//! The final decode of saved Recorder audio, after a capture and in Recover.

use super::lifecycle::{claim_recorder, load_decoder_model};
use super::{emit_error, emit_session, open_dto, RecorderDecoderModel, RecorderSessionDto};
use crate::asr::{self, AsrLanguage, AsrMode};
use crate::error::{AppError, Result};
use crate::microphone_audio::{BandlimitedChunkResampler, MicrophoneAudioError};
use crate::recorder_audio::{ms_to_samples, read_caf_metadata, read_caf_samples};
use crate::recorder_store::{
    RecorderSession, RecorderSessionId, RecorderStore, RecorderTranscriptUpdate,
};
use crate::state::{app_data_dir, AppState};
use crate::streaming_session;
use std::path::Path;

/// The quality pass rebuilds the text from the saved audio, so its success
/// settles whatever went wrong while recording.
pub(super) fn unresolved_failure(failure: Option<String>, refined: &Result<()>) -> Option<String> {
    refined.as_ref().err().and(failure)
}

/// Decode the audio that has no final transcript yet and replace the rows of
/// that part. Without any speech in it, the live rows stay.
pub(super) fn refine_recorder_transcript(
    app_support_dir: &Path,
    session: &RecorderSession,
    model: &RecorderDecoderModel,
) -> Result<()> {
    let Some(from_sample) = session.refine_from_sample else {
        return Ok(());
    };
    let samples = read_for_asr(&session.audio_path, from_sample)?;
    if samples.is_empty() {
        return Ok(());
    }

    let transcription = match model {
        RecorderDecoderModel::Whisper(ctx) => crate::transcribe::transcribe(ctx, &samples)?,
        RecorderDecoderModel::GigaAm(model) => model.transcribe_recording(&samples, |_| {})?,
        RecorderDecoderModel::QwenGguf(model) => {
            crate::commands::transcription::transcribe_qwen_recording(model, &samples, |_| {})?
        }
    };
    if transcription.segments.is_empty() {
        log::info!("Recorder {}: the quality pass found no speech", session.id);
        return Ok(());
    }

    let frame_count = read_caf_metadata(&session.audio_path)?.frames;
    let to_sample = |ms| {
        ms_to_samples(ms, session.sample_rate)
            .saturating_add(from_sample)
            .min(frame_count)
    };
    let updates = transcription
        .segments
        .into_iter()
        .map(|segment| RecorderTranscriptUpdate::Committed {
            start_sample: to_sample(segment.start_ms),
            end_sample: to_sample(segment.end_ms),
            text: segment.text,
            language: transcription.language.clone(),
        })
        .collect();
    RecorderStore::open_runtime(app_support_dir)?.replace_transcript(
        session.id,
        from_sample,
        updates,
    )
}

/// The 16 kHz copy for the decoder. The native-rate audio is read in blocks, so
/// this copy, 230 MB per hour, is all that stays in memory.
fn read_for_asr(audio_path: &Path, from_sample: u64) -> Result<Vec<f32>> {
    let audio_error = |error: MicrophoneAudioError| AppError::Audio(error.to_string());
    let metadata = read_caf_metadata(audio_path)?;
    let asr_rate = crate::audio::SAMPLE_RATE;
    let mut resampler =
        BandlimitedChunkResampler::new(metadata.sample_rate, asr_rate).map_err(audio_error)?;
    let frames = metadata.frames.saturating_sub(from_sample);
    let expected = frames * u64::from(asr_rate) / u64::from(metadata.sample_rate);
    let mut samples = Vec::with_capacity(expected as usize + 1);
    read_caf_samples(audio_path, from_sample, |block| {
        samples.extend(resampler.push_f32(block).map_err(audio_error)?.samples);
        Ok(())
    })?;
    samples.extend(resampler.finish().map_err(audio_error)?.samples);
    Ok(samples)
}

/// Save the audio of an interrupted recording and rebuild its missing text.
pub(super) async fn recover_recorder_impl(
    app: tauri::AppHandle,
    state: &AppState,
    id: RecorderSessionId,
) -> Result<RecorderSessionDto> {
    let app_support_dir = app_data_dir(&app)?;
    let asr_mutation = state.recorder_asr_mutation.lock().await;
    claim_recorder(state)?;
    drop(asr_mutation);
    let recovered = rebuild_session(&app, state, &app_support_dir, id).await;
    streaming_session::release_whisper_busy(&state.whisper_busy);
    emit_session(&app, &app_support_dir, id);
    recovered?;
    open_dto(&app_support_dir, id)
}

async fn rebuild_session(
    app: &tauri::AppHandle,
    state: &AppState,
    app_support_dir: &Path,
    id: RecorderSessionId,
) -> Result<()> {
    let store = RecorderStore::open_runtime(app_support_dir)?;
    let session = store.begin_recovery(id)?;
    emit_session(app, app_support_dir, id);
    if session.refine_from_sample.is_some() {
        let model = match load_usable_model(state, app_support_dir, &session).await {
            Ok(model) => model,
            Err(error) => {
                // Stays recoverable: the user can install a model and retry.
                let message =
                    format!("The audio is saved, but its text could not be rebuilt: {error}");
                store.mark_recoverable(id, &message)?;
                return Err(AppError::Transcribe(message));
            }
        };
        let app_support_dir = app_support_dir.to_path_buf();
        let refined = tokio::task::spawn_blocking(move || {
            refine_recorder_transcript(&app_support_dir, &session, &model)
        })
        .await
        .unwrap_or_else(|error| Err(AppError::Transcribe(error.to_string())));
        if let Err(error) = refined {
            log::error!("Recorder {id}: recovery could not rebuild the text: {error}");
            emit_error(
                app,
                Some(id),
                format!("The recording was recovered with its live text only: {error}"),
            );
        }
    }
    if let Err(error) = store.mark_completed(id) {
        store.mark_recoverable(id, &error.to_string())?;
        return Err(error);
    }
    Ok(())
}

/// The recording's own model, or the selected one when that is gone.
async fn load_usable_model(
    state: &AppState,
    app_support_dir: &Path,
    session: &RecorderSession,
) -> Result<RecorderDecoderModel> {
    let load = |model_id: String| async move {
        let spec = asr::resolve_selection(&model_id, AsrMode::Recorder, AsrLanguage::Auto)?;
        load_decoder_model(state, app_support_dir, spec).await
    };
    let own_error = match load(session.asr_model_id.clone()).await {
        Ok(model) => return Ok(model),
        Err(error) => error,
    };
    let selected = crate::settings::get_settings(app_support_dir)
        .active_model_transcription
        .unwrap_or_else(|| asr::DEFAULT_ASR_MODEL_ID.to_string());
    if selected == session.asr_model_id {
        return Err(own_error);
    }
    load(selected).await.map_err(|_| own_error)
}
