//! The state of the one live audio capture and what keeps it running. It
//! belongs to the backend, so that no window can lose it.

use crate::error::{AppError, Result};
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum LiveCapturePhase {
    Idle,
    Starting,
    Capturing,
    Stopping,
    Error,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum LiveCaptureSource {
    Streaming,
    Recorder,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LiveCaptureSnapshot {
    pub phase: LiveCapturePhase,
    pub session_id: Option<i64>,
    pub source: Option<LiveCaptureSource>,
    /// Where the clock of the recording starts: earlier than this capture when
    /// it continues a recording.
    pub started_at_ms: Option<i64>,
    pub generation: u64,
    pub revision: u64,
    pub error: Option<String>,
}

impl Default for LiveCaptureSnapshot {
    fn default() -> Self {
        Self {
            phase: LiveCapturePhase::Idle,
            session_id: None,
            source: None,
            started_at_ms: None,
            generation: 0,
            revision: 0,
            error: None,
        }
    }
}

impl LiveCaptureSnapshot {
    /// Whether a capture runs, or is about to, or still finishes.
    pub fn is_active(&self) -> bool {
        !matches!(self.phase, LiveCapturePhase::Idle | LiveCapturePhase::Error)
    }
}

/// `R` is the native capture: dropping it stops the audio. It changes together
/// with the state, under the caller's lock.
///
/// Each start has a generation. A late message of an earlier capture carries an
/// old one and changes nothing.
pub struct LiveCaptureCoordinator<R> {
    snapshot: LiveCaptureSnapshot,
    runtime: Option<R>,
}

impl<R> Default for LiveCaptureCoordinator<R> {
    fn default() -> Self {
        Self {
            snapshot: LiveCaptureSnapshot::default(),
            runtime: None,
        }
    }
}

impl<R> LiveCaptureCoordinator<R> {
    pub fn snapshot(&self) -> LiveCaptureSnapshot {
        self.snapshot.clone()
    }

    pub fn begin_start(
        &mut self,
        session_id: i64,
        source: LiveCaptureSource,
    ) -> Result<LiveCaptureSnapshot> {
        if self.snapshot.is_active() {
            return Err(AppError::Capture("another capture is active".into()));
        }
        self.snapshot.generation += 1;
        self.snapshot.session_id = Some(session_id);
        self.snapshot.source = Some(source);
        self.snapshot.started_at_ms = None;
        Ok(self.change(LiveCapturePhase::Starting, None))
    }

    /// Gives the runtime back when the start was cancelled in the meantime.
    pub fn install_runtime(
        &mut self,
        generation: u64,
        runtime: R,
        started_at_ms: i64,
    ) -> std::result::Result<LiveCaptureSnapshot, R> {
        if self.snapshot.generation != generation
            || self.snapshot.phase != LiveCapturePhase::Starting
        {
            return Err(runtime);
        }
        self.runtime = Some(runtime);
        self.snapshot.started_at_ms = Some(started_at_ms);
        Ok(self.change(LiveCapturePhase::Capturing, None))
    }

    /// Ends a start that never came to capture. When the user cancelled it,
    /// this is no error.
    pub fn abandon_start(
        &mut self,
        generation: u64,
        message: impl Into<String>,
    ) -> Result<LiveCaptureSnapshot> {
        self.require_generation(generation)?;
        if self.snapshot.phase == LiveCapturePhase::Starting {
            return Ok(self.change(LiveCapturePhase::Error, Some(message.into())));
        }
        self.finish_stop(generation)
    }

    /// Stops the capture of `source` only: a late Stop of one mode must not end
    /// a capture of the other.
    pub fn begin_stop(
        &mut self,
        source: LiveCaptureSource,
    ) -> Result<(LiveCaptureSnapshot, Option<R>)> {
        if let Some(owner) = self.snapshot.source.filter(|owner| *owner != source) {
            return Err(AppError::Capture(format!(
                "cannot stop {source:?}; the active live source is {owner:?}"
            )));
        }
        let snapshot = match self.snapshot.phase {
            LiveCapturePhase::Idle | LiveCapturePhase::Stopping => self.snapshot(),
            LiveCapturePhase::Error => self.become_idle(),
            LiveCapturePhase::Starting | LiveCapturePhase::Capturing => {
                self.change(LiveCapturePhase::Stopping, None)
            }
        };
        Ok((snapshot, self.runtime.take()))
    }

    /// An error stays visible until the next start or Stop.
    pub fn finish_stop(&mut self, generation: u64) -> Result<LiveCaptureSnapshot> {
        self.require_generation(generation)?;
        self.runtime = None;
        Ok(if self.snapshot.is_active() {
            self.become_idle()
        } else {
            self.snapshot()
        })
    }

    pub fn fail(
        &mut self,
        generation: u64,
        message: impl Into<String>,
    ) -> Result<(LiveCaptureSnapshot, Option<R>)> {
        self.require_generation(generation)?;
        if self.snapshot.phase == LiveCapturePhase::Idle {
            return Err(AppError::Capture("an idle capture cannot fail".into()));
        }
        let snapshot = self.change(LiveCapturePhase::Error, Some(message.into()));
        Ok((snapshot, self.runtime.take()))
    }

    fn require_generation(&self, generation: u64) -> Result<()> {
        if self.snapshot.generation == generation {
            return Ok(());
        }
        Err(AppError::Capture(format!(
            "stale live capture generation {generation}; current generation is {}",
            self.snapshot.generation
        )))
    }

    fn change(&mut self, phase: LiveCapturePhase, error: Option<String>) -> LiveCaptureSnapshot {
        self.snapshot.phase = phase;
        self.snapshot.error = error;
        self.snapshot.revision += 1;
        self.snapshot()
    }

    fn become_idle(&mut self) -> LiveCaptureSnapshot {
        self.snapshot.session_id = None;
        self.snapshot.source = None;
        self.snapshot.started_at_ms = None;
        self.change(LiveCapturePhase::Idle, None)
    }
}
