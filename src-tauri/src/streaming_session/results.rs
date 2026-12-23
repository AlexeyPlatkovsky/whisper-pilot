//! Non-blocking decode-result delivery for the live Meeting pipeline.

use super::{WindowResult, WindowResultKind};
use std::collections::VecDeque;
use std::sync::mpsc::{RecvError, SendError};
use std::sync::{Arc, Condvar, Mutex};

/// Durable Meeting windows wait for the persistence worker only up to this
/// fixed bound. A full queue terminates the session explicitly: retaining an
/// unbounded transcript in memory would eventually lose process stability,
/// while dropping a committed window would make the persisted transcript lie.
pub const COMMITTED_RESULT_QUEUE_CAPACITY: usize = 32;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ResultQueueTerminalError {
    CommittedCapacityExceeded,
}

impl ResultQueueTerminalError {
    pub const fn message(self) -> &'static str {
        match self {
            Self::CommittedCapacityExceeded => {
                "Meeting stopped because transcript persistence could not keep up with live decoding."
            }
        }
    }
}

/// A result channel gives durable work priority over display revisions.
/// Partial text is one conflated slot. Accepted committed text and capture gaps
/// remain lossless until the persistence worker receives them. At the fixed
/// durable capacity the channel fails closed with a terminal overload signal;
/// the decoder therefore never waits for a slow renderer or SQLite write.
struct ResultQueue {
    state: Mutex<ResultQueueState>,
    ready: Condvar,
}

struct ResultQueueState {
    results: VecDeque<WindowResult>,
    sender_count: usize,
    receiver_alive: bool,
    terminal_error: Option<ResultQueueTerminalError>,
}

pub struct ResultSender {
    inner: Arc<ResultQueue>,
}

pub struct ResultReceiver {
    inner: Arc<ResultQueue>,
}

impl ResultSender {
    /// Queues a result without blocking the decoder. It replaces a partial
    /// text that still waits, so text that is already final never does.
    pub fn send(&self, result: WindowResult) -> std::result::Result<(), SendError<WindowResult>> {
        let mut state = self
            .inner
            .state
            .lock()
            .expect("result queue mutex poisoned");
        if !state.receiver_alive {
            return Err(SendError(result));
        }
        state
            .results
            .retain(|queued| queued.kind != WindowResultKind::Partial);
        if result.kind != WindowResultKind::Partial
            && state.results.len() >= COMMITTED_RESULT_QUEUE_CAPACITY
        {
            state.terminal_error = Some(ResultQueueTerminalError::CommittedCapacityExceeded);
            // Closing the delivery side makes every decoder sender return
            // immediately. The receiver still drains accepted windows before
            // exposing the terminal error to the persistence lifecycle.
            state.receiver_alive = false;
            self.inner.ready.notify_all();
            return Err(SendError(result));
        }
        state.results.push_back(result);
        self.inner.ready.notify_one();
        Ok(())
    }
}

impl Clone for ResultSender {
    fn clone(&self) -> Self {
        let mut state = self
            .inner
            .state
            .lock()
            .expect("result queue mutex poisoned");
        state.sender_count = state.sender_count.saturating_add(1);
        drop(state);
        Self {
            inner: Arc::clone(&self.inner),
        }
    }
}

impl Drop for ResultSender {
    fn drop(&mut self) {
        let mut state = self
            .inner
            .state
            .lock()
            .expect("result queue mutex poisoned");
        state.sender_count = state.sender_count.saturating_sub(1);
        self.inner.ready.notify_all();
    }
}

impl ResultReceiver {
    /// Returns the terminal delivery reason after any accepted windows have
    /// been drained. Callers use it to fail the live session rather than
    /// incorrectly marking an overload-truncated transcript as complete.
    pub fn terminal_error(&self) -> Option<ResultQueueTerminalError> {
        self.inner
            .state
            .lock()
            .expect("result queue mutex poisoned")
            .terminal_error
    }

    pub fn recv(&self) -> std::result::Result<WindowResult, RecvError> {
        let mut state = self
            .inner
            .state
            .lock()
            .expect("result queue mutex poisoned");
        loop {
            if let Some(result) = state.results.pop_front() {
                return Ok(result);
            }
            if state.sender_count == 0 || !state.receiver_alive {
                return Err(RecvError);
            }
            state = self
                .inner
                .ready
                .wait(state)
                .expect("result queue mutex poisoned");
        }
    }

    #[cfg(test)]
    pub(super) fn try_recv(&self) -> Option<WindowResult> {
        let mut state = self
            .inner
            .state
            .lock()
            .expect("result queue mutex poisoned");
        state.results.pop_front()
    }
}

impl Drop for ResultReceiver {
    fn drop(&mut self) {
        let mut state = self
            .inner
            .state
            .lock()
            .expect("result queue mutex poisoned");
        state.receiver_alive = false;
        self.inner.ready.notify_all();
    }
}

pub fn result_channel() -> (ResultSender, ResultReceiver) {
    let inner = Arc::new(ResultQueue {
        state: Mutex::new(ResultQueueState {
            results: VecDeque::new(),
            sender_count: 1,
            receiver_alive: true,
            terminal_error: None,
        }),
        ready: Condvar::new(),
    });
    (
        ResultSender {
            inner: Arc::clone(&inner),
        },
        ResultReceiver { inner },
    )
}
