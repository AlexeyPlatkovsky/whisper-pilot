//! Process isolation for the native diarization engine — see ADR-013 and
//! docs/architecture/transcription.md, Diarization Process Isolation.
//!
//! The child is *this same binary* re-executed with a hidden argv mode
//! (`worker::WORKER_FLAG`); each attempt is independent. Split by concern:
//! [`transport`] (file formats), [`worker`] (child behavior), [`supervise`]
//! (parent supervisor + outcome classification). macOS only
//! (`std::os::unix::process::ExitStatusExt`).

pub(crate) mod supervise;
pub(crate) mod transport;
pub(crate) mod worker;

use crate::diarize::{installed_model, SpeakerTurn};
use crate::error::{AppError, Result};
use std::path::Path;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::Duration;

pub use supervise::{ChildOutcome, SupervisedRun};
pub use transport::WorkerRequest;
pub use worker::{worker_exit_code, worker_request_path, WORKER_FLAG};

use supervise::prepare_and_supervise;

/// How long the child may go silent before it is presumed hung and killed. It
/// speaks up while it computes, so the length of the recording does not matter.
pub const DEFAULT_INACTIVITY: Duration = Duration::from_secs(120);

/// How long a transport file may sit in the cache dir before it is presumed
/// abandoned. Generous enough that no in-flight run is ever swept.
const STALE_TRANSPORT_AGE: Duration = Duration::from_secs(6 * 60 * 60);

/// The speaker turns in `samples`, found in a child process.
pub fn diarize(app_support_dir: &Path, samples: &[f32]) -> Result<Vec<SpeakerTurn>> {
    installed_model(app_support_dir)?;
    let worker_exe = std::env::current_exe().map_err(|e| {
        AppError::Diarization(format!(
            "could not locate this executable to isolate diarization: {e}"
        ))
    })?;
    diarize_isolated(&worker_exe, app_support_dir, samples, DEFAULT_INACTIVITY).into_result()
}

/// Run diarization in a child process of `worker_exe`, which is this binary
/// itself except in tests: there `current_exe()` is the test.
pub fn diarize_isolated(
    worker_exe: &Path,
    app_support_dir: &Path,
    samples: &[f32],
    inactivity: Duration,
) -> ChildOutcome {
    let work_dir = app_support_dir.join("cache").join("diarize");
    if let Err(e) = std::fs::create_dir_all(&work_dir) {
        return ChildOutcome::Failed {
            code: None,
            detail: format!("could not prepare {}: {e}", work_dir.display()),
        };
    }
    supervise::sweep_stale_transports(&work_dir, STALE_TRANSPORT_AGE);

    // Unique per attempt: two recordings may be processed at a time.
    static ATTEMPT: AtomicU64 = AtomicU64::new(0);
    let tag = format!(
        "{}-{}",
        std::process::id(),
        ATTEMPT.fetch_add(1, Ordering::Relaxed)
    );
    let samples_path = work_dir.join(format!("samples-{tag}.f32"));
    let output_path = work_dir.join(format!("turns-{tag}.json"));
    let request_path = work_dir.join(format!("request-{tag}.json"));

    let request = WorkerRequest {
        app_support_dir: app_support_dir.to_path_buf(),
        samples_path,
        output_path,
    };
    let outcome = prepare_and_supervise(worker_exe, &request, &request_path, samples, inactivity);
    let WorkerRequest {
        samples_path,
        output_path,
        ..
    } = request;

    // Best-effort: a leftover sample file is harmless but can be ~55MB, so it
    // is worth removing even when the child died badly.
    for path in [&samples_path, &output_path, &request_path] {
        let _ = std::fs::remove_file(path);
    }

    outcome
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_missing_model_is_named_before_any_process_starts() {
        let dir = tempfile::tempdir().unwrap();

        let error = diarize(dir.path(), &[0.0; 16]).unwrap_err();

        assert!(matches!(error, AppError::DiarizationModelNotFound));
        assert!(!dir.path().join("cache").exists());
    }
}
