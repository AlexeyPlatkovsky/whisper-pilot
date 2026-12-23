use whisperpilot_lib::live_capture::LiveCaptureSource;
use whisperpilot_lib::recorder_shortcut::{
    RecorderShortcut, RecorderShortcutAction, RecorderShortcutCaptureState,
    RecorderShortcutContext, RecorderShortcutEvent, RecorderShortcutGate,
    DEFAULT_RECORDER_SHORTCUT,
};

fn context(
    state: RecorderShortcutCaptureState,
    owner: Option<LiveCaptureSource>,
) -> RecorderShortcutContext {
    RecorderShortcutContext { state, owner }
}

#[test]
fn default_and_configurable_accelerators_are_canonical_and_validated() {
    assert_eq!(DEFAULT_RECORDER_SHORTCUT, "Control+Option+Space");
    assert_eq!(
        RecorderShortcut::parse(DEFAULT_RECORDER_SHORTCUT)
            .unwrap()
            .as_str(),
        DEFAULT_RECORDER_SHORTCUT
    );
    assert_eq!(
        RecorderShortcut::parse("ctrl+alt+r").unwrap().as_str(),
        "Control+Option+R"
    );
    assert!(RecorderShortcut::parse("Space").is_err());
    assert!(RecorderShortcut::parse("Control+Option").is_err());
    assert!(RecorderShortcut::parse("Control+Option+NotAKey").is_err());
}

#[test]
fn repeated_press_collapses_until_release() {
    let mut gate = RecorderShortcutGate::default();
    let idle = context(RecorderShortcutCaptureState::Idle, None);

    assert_eq!(
        gate.handle(RecorderShortcutEvent::Pressed { repeat: false }, idle),
        RecorderShortcutAction::StartRecorder
    );
    assert_eq!(
        gate.handle(RecorderShortcutEvent::Pressed { repeat: true }, idle),
        RecorderShortcutAction::Ignore
    );
    assert_eq!(
        gate.handle(RecorderShortcutEvent::Pressed { repeat: false }, idle),
        RecorderShortcutAction::Ignore
    );
    assert_eq!(
        gate.handle(RecorderShortcutEvent::Released, idle),
        RecorderShortcutAction::Ignore
    );
    assert_eq!(
        gate.handle(RecorderShortcutEvent::Pressed { repeat: false }, idle),
        RecorderShortcutAction::StartRecorder
    );
}

#[test]
fn shortcut_toggles_only_recorder_and_ignores_non_actionable_phases() {
    let cases = [
        (
            context(
                RecorderShortcutCaptureState::Capturing,
                Some(LiveCaptureSource::Recorder),
            ),
            RecorderShortcutAction::StopRecorder,
        ),
        (
            context(
                RecorderShortcutCaptureState::Capturing,
                Some(LiveCaptureSource::Streaming),
            ),
            RecorderShortcutAction::RejectOtherLiveSource,
        ),
        (
            context(
                RecorderShortcutCaptureState::Stopping,
                Some(LiveCaptureSource::Recorder),
            ),
            RecorderShortcutAction::Ignore,
        ),
    ];

    for (context, expected) in cases {
        let mut gate = RecorderShortcutGate::default();
        assert_eq!(
            gate.handle(RecorderShortcutEvent::Pressed { repeat: false }, context,),
            expected
        );
    }
}
