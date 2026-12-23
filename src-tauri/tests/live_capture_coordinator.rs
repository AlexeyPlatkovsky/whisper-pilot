use whisperpilot_lib::live_capture::{
    LiveCaptureCoordinator, LiveCapturePhase, LiveCaptureSnapshot, LiveCaptureSource,
};

type Coordinator = LiveCaptureCoordinator<&'static str>;

const MEETING: LiveCaptureSource = LiveCaptureSource::Streaming;
const RECORDER: LiveCaptureSource = LiveCaptureSource::Recorder;

fn capturing(session_id: i64) -> (Coordinator, LiveCaptureSnapshot) {
    let mut coordinator = Coordinator::default();
    let starting = coordinator.begin_start(session_id, MEETING).unwrap();
    let snapshot = coordinator
        .install_runtime(starting.generation, "microphone", 1_000)
        .unwrap();
    (coordinator, snapshot)
}

#[test]
fn every_step_of_a_capture_is_a_newer_snapshot() {
    let mut coordinator = Coordinator::default();
    let idle = coordinator.snapshot();
    let starting = coordinator.begin_start(41, MEETING).unwrap();
    let capturing = coordinator
        .install_runtime(starting.generation, "microphone", 1_000)
        .unwrap();
    let (stopping, runtime) = coordinator.begin_stop(MEETING).unwrap();
    let stopped = coordinator.finish_stop(starting.generation).unwrap();

    assert_eq!(runtime, Some("microphone"));
    let steps = [&idle, &starting, &capturing, &stopping, &stopped];
    assert_eq!(
        steps.map(|step| (step.phase, step.session_id, step.is_active())),
        [
            (LiveCapturePhase::Idle, None, false),
            (LiveCapturePhase::Starting, Some(41), true),
            (LiveCapturePhase::Capturing, Some(41), true),
            (LiveCapturePhase::Stopping, Some(41), true),
            (LiveCapturePhase::Idle, None, false),
        ]
    );
    assert_eq!(
        steps.map(|step| step.started_at_ms),
        [None, None, Some(1_000), Some(1_000), None]
    );
    assert!(steps.is_sorted_by(|a, b| a.revision < b.revision));
    assert!(steps[1..].iter().all(|step| step.generation == 1));
}

#[test]
fn a_second_start_is_refused_and_changes_nothing() {
    let (mut coordinator, running) = capturing(7);

    assert!(coordinator.begin_start(8, RECORDER).is_err());

    assert_eq!(coordinator.snapshot(), running);
}

#[test]
fn a_repeated_stop_changes_nothing() {
    let (mut coordinator, running) = capturing(7);
    let (stopping, _) = coordinator.begin_stop(MEETING).unwrap();
    assert_eq!(
        coordinator.begin_stop(MEETING).unwrap(),
        (stopping, None),
        "a duplicate Stop while the text is still being saved"
    );
    let idle = coordinator.finish_stop(running.generation).unwrap();

    assert_eq!(coordinator.begin_stop(MEETING).unwrap(), (idle, None));
}

#[test]
fn late_messages_of_an_earlier_capture_change_nothing() {
    let (mut coordinator, first) = capturing(10);
    coordinator.begin_stop(MEETING).unwrap();
    coordinator.finish_stop(first.generation).unwrap();
    let second = coordinator.begin_start(11, MEETING).unwrap();

    let old = first.generation;
    assert_eq!(coordinator.install_runtime(old, "late", 1_000), Err("late"));
    assert!(coordinator.finish_stop(old).is_err());
    assert!(coordinator.fail(old, "late failure").is_err());
    assert!(coordinator.abandon_start(old, "late failure").is_err());
    assert_eq!(coordinator.snapshot(), second);

    coordinator
        .install_runtime(second.generation, "second microphone", 1_000)
        .unwrap();
    assert!(coordinator.finish_stop(old).is_err());
    let (_, runtime) = coordinator.begin_stop(MEETING).unwrap();
    assert_eq!(runtime, Some("second microphone"));
}

#[test]
fn a_failure_ends_the_capture_and_stays_visible_until_the_next_start() {
    let (mut coordinator, running) = capturing(25);

    let (failed, runtime) = coordinator
        .fail(running.generation, "the microphone is gone")
        .unwrap();
    let finished = coordinator.finish_stop(running.generation).unwrap();

    assert_eq!(runtime, Some("microphone"));
    assert_eq!(failed.phase, LiveCapturePhase::Error);
    assert_eq!(failed.session_id, Some(25));
    assert_eq!(failed.error.as_deref(), Some("the microphone is gone"));
    assert_eq!(finished, failed);
    let restarted = coordinator.begin_start(25, MEETING).unwrap();
    assert_eq!(restarted.error, None);
}

#[test]
fn a_start_that_fails_is_an_error() {
    let mut coordinator = Coordinator::default();
    let starting = coordinator.begin_start(31, MEETING).unwrap();

    let failed = coordinator
        .abandon_start(starting.generation, "no permission")
        .unwrap();

    assert_eq!(failed.phase, LiveCapturePhase::Error);
    assert_eq!(failed.error.as_deref(), Some("no permission"));
}

#[test]
fn a_start_that_the_user_cancelled_is_not_an_error() {
    let mut coordinator = Coordinator::default();
    let starting = coordinator.begin_start(31, MEETING).unwrap();
    let (stopping, runtime) = coordinator.begin_stop(MEETING).unwrap();
    assert_eq!(
        (stopping.phase, runtime),
        (LiveCapturePhase::Stopping, None)
    );

    let late = coordinator.install_runtime(starting.generation, "late microphone", 1_000);
    let idle = coordinator
        .abandon_start(starting.generation, "the start was cancelled")
        .unwrap();

    assert_eq!(late, Err("late microphone"));
    assert_eq!((idle.phase, idle.error), (LiveCapturePhase::Idle, None));
}

#[test]
fn one_mode_cannot_stop_the_capture_of_the_other() {
    let (mut coordinator, running) = capturing(51);

    assert!(coordinator.begin_stop(RECORDER).is_err());

    assert_eq!(coordinator.snapshot(), running);
}
