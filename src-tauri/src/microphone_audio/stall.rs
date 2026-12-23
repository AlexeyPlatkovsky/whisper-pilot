//! Detects a microphone that stopped delivering audio.
//!
//! CoreAudio keeps calling back with silence while the input is alive, so
//! missing callbacks mean the device is gone. CPAL 0.17.3 does not report that
//! for the default input: it installs an empty error callback for it.

use std::time::{Duration, Instant};

#[cfg(target_os = "macos")]
pub(super) const POLL_INTERVAL: Duration = Duration::from_millis(500);
/// A Bluetooth headset may need seconds to switch to its microphone profile.
const FIRST_CALLBACK_LIMIT: Duration = Duration::from_secs(10);
const SILENT_DEVICE_LIMIT: Duration = Duration::from_secs(3);

pub(super) struct StallDetector {
    callbacks: u64,
    last_progress: Instant,
}

impl StallDetector {
    pub(super) fn new(now: Instant) -> Self {
        Self {
            callbacks: 0,
            last_progress: now,
        }
    }

    /// `callbacks` is the running total. Returns true once the input is lost.
    pub(super) fn is_stalled(&mut self, callbacks: u64, now: Instant) -> bool {
        if callbacks != self.callbacks {
            self.callbacks = callbacks;
            self.last_progress = now;
        }
        let limit = if self.callbacks == 0 {
            FIRST_CALLBACK_LIMIT
        } else {
            SILENT_DEVICE_LIMIT
        };
        now.duration_since(self.last_progress) >= limit
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn after(start: Instant, millis: u64) -> Instant {
        start + Duration::from_millis(millis)
    }

    #[test]
    fn a_device_that_stops_calling_back_is_reported_after_three_seconds() {
        let start = Instant::now();
        let mut detector = StallDetector::new(start);

        assert!(!detector.is_stalled(40, after(start, 500)));
        assert!(!detector.is_stalled(40, after(start, 3_499)));
        assert!(detector.is_stalled(40, after(start, 3_500)));
    }

    #[test]
    fn continued_callbacks_never_count_as_a_stall() {
        let start = Instant::now();
        let mut detector = StallDetector::new(start);

        assert!((1..=600).all(|tick| !detector.is_stalled(tick, after(start, tick * 500))));
    }

    #[test]
    fn a_slow_first_callback_gets_ten_seconds() {
        let start = Instant::now();
        let mut detector = StallDetector::new(start);

        assert!(!detector.is_stalled(0, after(start, 9_999)));
        assert!(detector.is_stalled(0, after(start, 10_000)));
    }
}
