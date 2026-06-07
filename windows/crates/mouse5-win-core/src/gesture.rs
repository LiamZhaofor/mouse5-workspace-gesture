use std::collections::VecDeque;

use crate::config::{Config, GestureConfig};

#[derive(Debug, Copy, Clone, Eq, PartialEq)]
pub enum Direction {
    Left,
    Right,
}

impl Direction {
    pub fn inverted(self) -> Self {
        match self {
            Self::Left => Self::Right,
            Self::Right => Self::Left,
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub enum GestureEvent {
    ButtonDown {
        timestamp_ms: u64,
    },
    ButtonUp {
        timestamp_ms: u64,
    },
    RawDelta {
        dx: i32,
        dy: i32,
        timestamp_ms: u64,
        device: Option<String>,
    },
    Timeout {
        timestamp_ms: u64,
    },
    Cancel {
        reason: String,
        timestamp_ms: u64,
    },
}

#[derive(Debug, Clone, PartialEq)]
pub enum GestureOutcome {
    None,
    ClickTaskView,
    BeginDrag {
        progress: f32,
        direction_hint: Direction,
        dx: i32,
        dy: i32,
    },
    UpdateDrag {
        progress: f32,
        dx: i32,
        dy: i32,
    },
    Commit(Direction),
    CancelDrag(String),
}

#[derive(Debug, Copy, Clone, PartialEq)]
pub struct GestureSample {
    pub timestamp_ms: u64,
    pub dx: i32,
    pub dy: i32,
}

#[derive(Debug, Clone, PartialEq)]
pub enum GestureState {
    Idle,
    Pressed(PressedState),
    Dragging(DraggingState),
    Ignored(IgnoredState),
}

impl Default for GestureState {
    fn default() -> Self {
        Self::Idle
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct PressedState {
    pub started_at_ms: u64,
    pub total_dx: i32,
    pub total_dy: i32,
    pub samples: VecDeque<GestureSample>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct DraggingState {
    pub started_at_ms: u64,
    pub total_dx: i32,
    pub total_dy: i32,
    pub samples: VecDeque<GestureSample>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct IgnoredState {
    pub started_at_ms: u64,
    pub reason: String,
}

#[derive(Debug, Clone)]
pub struct GestureStateMachine {
    config: Config,
    state: GestureState,
}

impl GestureStateMachine {
    pub fn new(config: Config) -> Self {
        Self {
            config: config.sanitized(),
            state: GestureState::Idle,
        }
    }

    pub fn state(&self) -> &GestureState {
        &self.state
    }

    pub fn update_config(&mut self, config: Config) {
        self.config = config.sanitized();
    }

    pub fn handle(&mut self, event: GestureEvent) -> GestureOutcome {
        match event {
            GestureEvent::ButtonDown { timestamp_ms } => {
                self.state = GestureState::Pressed(PressedState {
                    started_at_ms: timestamp_ms,
                    total_dx: 0,
                    total_dy: 0,
                    samples: VecDeque::new(),
                });
                GestureOutcome::None
            }
            GestureEvent::RawDelta {
                dx,
                dy,
                timestamp_ms,
                ..
            } => self.handle_delta(dx, dy, timestamp_ms),
            GestureEvent::ButtonUp { timestamp_ms } => self.handle_button_up(timestamp_ms),
            GestureEvent::Timeout { timestamp_ms } => self.handle_timeout(timestamp_ms),
            GestureEvent::Cancel { reason, .. } => {
                let was_dragging = matches!(self.state, GestureState::Dragging(_));
                self.state = GestureState::Idle;
                if was_dragging {
                    GestureOutcome::CancelDrag(reason)
                } else {
                    GestureOutcome::None
                }
            }
        }
    }

    fn handle_delta(&mut self, dx: i32, dy: i32, timestamp_ms: u64) -> GestureOutcome {
        match &mut self.state {
            GestureState::Idle | GestureState::Ignored(_) => GestureOutcome::None,
            GestureState::Pressed(pressed) => {
                pressed.total_dx += dx;
                pressed.total_dy += dy;
                push_sample(
                    &mut pressed.samples,
                    GestureSample {
                        timestamp_ms,
                        dx: pressed.total_dx,
                        dy: pressed.total_dy,
                    },
                    self.config.gesture.velocity_window_ms,
                );

                let abs_dx = pressed.total_dx.abs();
                let abs_dy = pressed.total_dy.abs();
                if self.config.input.vertical_reject
                    && abs_dy >= self.config.input.drag_threshold
                    && abs_dy >= abs_dx
                {
                    let started_at_ms = pressed.started_at_ms;
                    self.state = GestureState::Ignored(IgnoredState {
                        started_at_ms,
                        reason: "vertical movement rejected".to_owned(),
                    });
                    return GestureOutcome::None;
                }

                if abs_dx >= self.config.input.drag_threshold && abs_dx > abs_dy {
                    let total_dx = pressed.total_dx;
                    let total_dy = pressed.total_dy;
                    let dragging = DraggingState {
                        started_at_ms: pressed.started_at_ms,
                        total_dx,
                        total_dy,
                        samples: pressed.samples.clone(),
                    };
                    let progress = drag_progress(dragging.total_dx, &self.config.gesture);
                    let direction_hint = direction_from_dx(dragging.total_dx, &self.config.gesture);
                    self.state = GestureState::Dragging(dragging);
                    return GestureOutcome::BeginDrag {
                        progress,
                        direction_hint,
                        dx: total_dx,
                        dy: total_dy,
                    };
                }

                GestureOutcome::None
            }
            GestureState::Dragging(dragging) => {
                dragging.total_dx += dx;
                dragging.total_dy += dy;
                push_sample(
                    &mut dragging.samples,
                    GestureSample {
                        timestamp_ms,
                        dx: dragging.total_dx,
                        dy: dragging.total_dy,
                    },
                    self.config.gesture.velocity_window_ms,
                );
                GestureOutcome::UpdateDrag {
                    progress: drag_progress(dragging.total_dx, &self.config.gesture),
                    dx: dragging.total_dx,
                    dy: dragging.total_dy,
                }
            }
        }
    }

    fn handle_button_up(&mut self, timestamp_ms: u64) -> GestureOutcome {
        let state = std::mem::take(&mut self.state);
        match state {
            GestureState::Idle | GestureState::Ignored(_) => GestureOutcome::None,
            GestureState::Pressed(pressed) => {
                let elapsed = timestamp_ms.saturating_sub(pressed.started_at_ms);
                let distance = pressed.total_dx.abs().max(pressed.total_dy.abs());
                if elapsed <= self.config.input.click_max_time_ms
                    && distance <= self.config.input.click_max_move
                {
                    GestureOutcome::ClickTaskView
                } else {
                    GestureOutcome::None
                }
            }
            GestureState::Dragging(dragging) => {
                let progress = drag_progress(dragging.total_dx, &self.config.gesture);
                let velocity = velocity_px_per_ms(&dragging.samples, timestamp_ms);
                let fast_enough = velocity.abs() >= self.config.gesture.slow_swipe_threshold;
                if progress.abs() >= self.config.gesture.commit_distance || fast_enough {
                    GestureOutcome::Commit(direction_from_dx(
                        dragging.total_dx + velocity.signum() as i32,
                        &self.config.gesture,
                    ))
                } else {
                    GestureOutcome::CancelDrag("drag released below commit threshold".to_owned())
                }
            }
        }
    }

    fn handle_timeout(&mut self, timestamp_ms: u64) -> GestureOutcome {
        let timed_out = match &self.state {
            GestureState::Pressed(pressed) => {
                timestamp_ms.saturating_sub(pressed.started_at_ms)
                    >= self.config.input.stuck_timeout_ms
            }
            GestureState::Dragging(dragging) => {
                timestamp_ms.saturating_sub(dragging.started_at_ms)
                    >= self.config.input.stuck_timeout_ms
            }
            GestureState::Ignored(ignored) => {
                timestamp_ms.saturating_sub(ignored.started_at_ms)
                    >= self.config.input.stuck_timeout_ms
            }
            GestureState::Idle => false,
        };

        if timed_out {
            let was_dragging = matches!(self.state, GestureState::Dragging(_));
            self.state = GestureState::Idle;
            if was_dragging {
                GestureOutcome::CancelDrag("stuck gesture timeout".to_owned())
            } else {
                GestureOutcome::None
            }
        } else {
            GestureOutcome::None
        }
    }
}

fn push_sample(samples: &mut VecDeque<GestureSample>, sample: GestureSample, window_ms: u64) {
    samples.push_back(sample);
    while let Some(front) = samples.front() {
        if sample.timestamp_ms.saturating_sub(front.timestamp_ms) <= window_ms {
            break;
        }
        samples.pop_front();
    }
}

fn drag_progress(dx: i32, config: &GestureConfig) -> f32 {
    let adjusted = dx as f32 * config.sensitivity * (1.0 + config.tracking_boost * 0.05);
    (adjusted / 1_000.0).clamp(-1.0, 1.0)
}

fn direction_from_dx(dx: i32, config: &GestureConfig) -> Direction {
    let direction = if dx < 0 {
        Direction::Right
    } else {
        Direction::Left
    };
    if config.invert_direction {
        direction.inverted()
    } else {
        direction
    }
}

fn velocity_px_per_ms(samples: &VecDeque<GestureSample>, timestamp_ms: u64) -> f32 {
    let Some(first) = samples.front() else {
        return 0.0;
    };
    let Some(last) = samples.back() else {
        return 0.0;
    };
    let elapsed = last
        .timestamp_ms
        .saturating_sub(first.timestamp_ms)
        .max(timestamp_ms.saturating_sub(first.timestamp_ms))
        .max(1);
    (last.dx - first.dx) as f32 / elapsed as f32
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::Config;

    #[test]
    fn short_press_clicks_task_view() {
        let mut machine = GestureStateMachine::new(Config::default());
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
    fn horizontal_threshold_begins_drag() {
        let mut machine = GestureStateMachine::new(Config::default());
        machine.handle(GestureEvent::ButtonDown { timestamp_ms: 0 });
        assert_eq!(
            machine.handle(GestureEvent::RawDelta {
                dx: -20,
                dy: 2,
                timestamp_ms: 10,
                device: None,
            }),
            GestureOutcome::BeginDrag {
                progress: -0.022,
                direction_hint: Direction::Right,
                dx: -20,
                dy: 2,
            }
        );
    }

    #[test]
    fn vertical_motion_is_ignored() {
        let mut machine = GestureStateMachine::new(Config::default());
        machine.handle(GestureEvent::ButtonDown { timestamp_ms: 0 });
        assert_eq!(
            machine.handle(GestureEvent::RawDelta {
                dx: 3,
                dy: 18,
                timestamp_ms: 10,
                device: None,
            }),
            GestureOutcome::None
        );
        assert!(matches!(machine.state(), GestureState::Ignored(_)));
    }

    #[test]
    fn drag_release_commits_by_distance() {
        let mut machine = GestureStateMachine::new(Config::default());
        machine.handle(GestureEvent::ButtonDown { timestamp_ms: 0 });
        machine.handle(GestureEvent::RawDelta {
            dx: -350,
            dy: 0,
            timestamp_ms: 100,
            device: None,
        });
        assert_eq!(
            machine.handle(GestureEvent::ButtonUp { timestamp_ms: 150 }),
            GestureOutcome::Commit(Direction::Right)
        );
    }

    #[test]
    fn drag_release_cancels_below_threshold() {
        let mut config = Config::default();
        config.gesture.slow_swipe_threshold = 1.0;
        let mut machine = GestureStateMachine::new(config);
        machine.handle(GestureEvent::ButtonDown { timestamp_ms: 0 });
        machine.handle(GestureEvent::RawDelta {
            dx: -20,
            dy: 0,
            timestamp_ms: 100,
            device: None,
        });
        assert!(matches!(
            machine.handle(GestureEvent::ButtonUp { timestamp_ms: 250 }),
            GestureOutcome::CancelDrag(_)
        ));
    }

    #[test]
    fn timeout_resets_stuck_drag() {
        let mut machine = GestureStateMachine::new(Config::default());
        machine.handle(GestureEvent::ButtonDown { timestamp_ms: 0 });
        machine.handle(GestureEvent::RawDelta {
            dx: 40,
            dy: 0,
            timestamp_ms: 10,
            device: None,
        });
        assert_eq!(
            machine.handle(GestureEvent::Timeout {
                timestamp_ms: 2_600
            }),
            GestureOutcome::CancelDrag("stuck gesture timeout".to_owned())
        );
        assert!(matches!(machine.state(), GestureState::Idle));
    }
}
