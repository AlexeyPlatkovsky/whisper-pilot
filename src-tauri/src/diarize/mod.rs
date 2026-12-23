//! Who speaks when. speakrs finds the speaker turns (ADR-024), [`speakers`]
//! puts them on the segments of a transcript.

pub(crate) mod speakers;

pub use speakers::SpeakerTurn;
pub use speakers::{apply_diarization_outcome, assign_speaker_ids, merge_segments_with_turns};

use crate::error::{AppError, Result};
use crate::models;
use speakrs::segment::Segment;
use speakrs::{ExecutionMode, OwnedDiarizationPipeline};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

pub const DIARIZATION_MODEL_ID: &str = "pyannote-wespeaker";

/// The directory with the files of the speaker model, once all of them are here.
pub(crate) fn installed_model(app_support_dir: &Path) -> Result<PathBuf> {
    models::primary_asset_path(app_support_dir, DIARIZATION_MODEL_ID)
        .filter(|_| models::is_downloaded(app_support_dir, DIARIZATION_MODEL_ID))
        .and_then(|file| file.parent().map(Path::to_path_buf))
        .ok_or(AppError::DiarizationModelNotFound)
}

/// The speaker turns in 16 kHz mono `samples`, in the order of their start.
/// Runs in this process; the app goes through `diarize_process` (ADR-013).
pub fn diarize_samples(app_support_dir: &Path, samples: &[f32]) -> Result<Vec<SpeakerTurn>> {
    let failed = |error: speakrs::PipelineError| AppError::Diarization(error.to_string());
    let model = installed_model(app_support_dir)?;
    let mut pipeline =
        OwnedDiarizationPipeline::from_dir(&model, ExecutionMode::Cpu).map_err(failed)?;
    let result = pipeline.run(samples).map_err(failed)?;
    Ok(speaker_turns(&result.discrete_diarization.to_segments()))
}

/// Numbers the speakers in the order in which they are first heard.
fn speaker_turns(segments: &[Segment]) -> Vec<SpeakerTurn> {
    let mut segments: Vec<&Segment> = segments.iter().collect();
    segments.sort_by(|a, b| a.start.total_cmp(&b.start));
    let to_ms = |seconds: f64| (seconds * 1_000.0).round() as u32;
    let mut speakers = BTreeMap::new();
    segments
        .into_iter()
        .map(|segment| {
            let next = speakers.len() as i32;
            SpeakerTurn {
                start_ms: to_ms(segment.start),
                end_ms: to_ms(segment.end),
                speaker: *speakers.entry(segment.speaker.as_str()).or_insert(next),
            }
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn speakers_are_numbered_as_they_are_first_heard() {
        let turns = speaker_turns(&[
            Segment::new(4.0, 6.5, "SPEAKER_00"),
            Segment::new(0.25, 4.0, "SPEAKER_01"),
            Segment::new(7.0, 8.0, "SPEAKER_01"),
        ]);

        let turn = |start_ms, end_ms, speaker| SpeakerTurn {
            start_ms,
            end_ms,
            speaker,
        };
        assert_eq!(
            turns,
            [
                turn(250, 4_000, 0),
                turn(4_000, 6_500, 1),
                turn(7_000, 8_000, 0)
            ]
        );
    }

    #[test]
    fn a_missing_file_of_the_model_is_named_as_a_missing_model() {
        let dir = tempfile::tempdir().unwrap();
        let entry = models::CATALOG
            .iter()
            .find(|entry| entry.id == DIARIZATION_MODEL_ID)
            .unwrap();
        let paths = models::asset_paths(dir.path(), entry.id).unwrap();
        std::fs::create_dir_all(paths[0].parent().unwrap()).unwrap();
        for (path, asset) in paths.iter().zip(entry.assets).skip(1) {
            let file = std::fs::File::create(path).unwrap();
            file.set_len(asset.size_bytes).unwrap();
        }

        let error = diarize_samples(dir.path(), &[0.0; 16_000]).unwrap_err();

        assert!(matches!(error, AppError::DiarizationModelNotFound));
    }
}
