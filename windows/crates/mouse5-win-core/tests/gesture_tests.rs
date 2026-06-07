use mouse5_win_core::*;

fn machine() -> GestureStateMachine {
    GestureStateMachine::new(Config::default())
}

#[test]
fn click_becomes_task_view() {
    let mut machine = machine();
    assert_eq!(
        machine.handle(GestureEvent::ButtonDown { timestamp_ms: 0 }),
        GestureOutcome::None
    );
    assert_eq!(
        machine.handle(GestureEvent::ButtonUp { timestamp_ms: 100 }),
        GestureOutcome::ClickTaskView
    );
}

#[test]
fn horizontal_motion_enters_drag_and_commits_direction() {
    let mut machine = machine();
    machine.handle(GestureEvent::ButtonDown { timestamp_ms: 0 });

    let begin = machine.handle(GestureEvent::RawDelta {
        dx: 350,
        dy: 2,
        device: Some("mouse".into()),
        timestamp_ms: 16,
    });
    assert!(matches!(
        begin,
        GestureOutcome::BeginDrag {
            direction_hint: Direction::Left,
            dx: 350,
            dy: 2,
            ..
        }
    ));

    let commit = machine.handle(GestureEvent::ButtonUp { timestamp_ms: 30 });
    assert_eq!(commit, GestureOutcome::Commit(Direction::Left));
}

#[test]
fn invert_direction_flips_commit() {
    let mut config = Config::default();
    config.gesture.invert_direction = true;
    let mut machine = GestureStateMachine::new(config);
    machine.handle(GestureEvent::ButtonDown { timestamp_ms: 0 });
    machine.handle(GestureEvent::RawDelta {
        dx: 350,
        dy: 0,
        device: None,
        timestamp_ms: 10,
    });
    let commit = machine.handle(GestureEvent::ButtonUp { timestamp_ms: 20 });
    assert_eq!(commit, GestureOutcome::Commit(Direction::Right));
}

#[test]
fn vertical_motion_is_ignored() {
    let mut machine = machine();
    machine.handle(GestureEvent::ButtonDown { timestamp_ms: 0 });
    machine.handle(GestureEvent::RawDelta {
        dx: 2,
        dy: 20,
        device: None,
        timestamp_ms: 10,
    });
    assert_eq!(
        machine.handle(GestureEvent::ButtonUp { timestamp_ms: 20 }),
        GestureOutcome::None
    );
}

#[test]
fn timeout_cancels_pressed_state() {
    let mut machine = machine();
    machine.handle(GestureEvent::ButtonDown { timestamp_ms: 0 });
    assert_eq!(
        machine.handle(GestureEvent::Timeout {
            timestamp_ms: 3_000
        }),
        GestureOutcome::None
    );
    assert!(matches!(machine.state(), GestureState::Idle));
}

#[test]
fn config_roundtrip() {
    let config = Config::default();
    let text = toml::to_string_pretty(&config).unwrap();
    let parsed: Config = toml::from_str(&text).unwrap();
    assert_eq!(config, parsed);
}
