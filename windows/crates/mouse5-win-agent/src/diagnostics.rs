use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::thread;

use eframe::egui;
use mouse5_win_core::{Direction, DragProviderHealth, GestureEvent, GestureOutcome};
use parking_lot::Mutex;

#[derive(Debug, Clone)]
pub struct DiagnosticsSnapshot {
    pub enabled: bool,
    pub task_view_open_guess: bool,
    pub active_provider: String,
    pub native_ready: bool,
    pub native_reason: String,
    pub overlay_ready: bool,
    pub overlay_reason: String,
    pub last_provider_error: String,
    pub last_button_event: String,
    pub last_raw_dx: i32,
    pub last_raw_dy: i32,
    pub last_raw_device: String,
    pub last_gesture_outcome: String,
    pub last_action: String,
    pub last_error: String,
    pub event_count: u64,
    pub config_path: String,
}

impl DiagnosticsSnapshot {
    pub fn new(config_path: impl Into<String>) -> Self {
        Self {
            enabled: true,
            task_view_open_guess: false,
            active_provider: "none".to_owned(),
            native_ready: false,
            native_reason: "not sampled yet".to_owned(),
            overlay_ready: false,
            overlay_reason: "not sampled yet".to_owned(),
            last_provider_error: "none".to_owned(),
            last_button_event: "none".to_owned(),
            last_raw_dx: 0,
            last_raw_dy: 0,
            last_raw_device: "none".to_owned(),
            last_gesture_outcome: "none".to_owned(),
            last_action: "started".to_owned(),
            last_error: "none".to_owned(),
            event_count: 0,
            config_path: config_path.into(),
        }
    }
}

#[derive(Clone)]
pub struct DiagnosticsHandle {
    state: Arc<Mutex<DiagnosticsSnapshot>>,
    window_open: Arc<AtomicBool>,
}

impl DiagnosticsHandle {
    pub fn new(config_path: impl Into<String>) -> Self {
        Self {
            state: Arc::new(Mutex::new(DiagnosticsSnapshot::new(config_path))),
            window_open: Arc::new(AtomicBool::new(false)),
        }
    }

    pub fn set_enabled(&self, enabled: bool) {
        self.update(|snapshot| {
            snapshot.enabled = enabled;
            snapshot.last_action = if enabled {
                "enabled from tray".to_owned()
            } else {
                "disabled".to_owned()
            };
        });
    }

    pub fn record_event(&self, event: &GestureEvent) {
        self.update(|snapshot| {
            snapshot.event_count += 1;
            match event {
                GestureEvent::ButtonDown { timestamp_ms } => {
                    snapshot.last_button_event = format!("Mouse5 down at {timestamp_ms}ms");
                }
                GestureEvent::ButtonUp { timestamp_ms } => {
                    snapshot.last_button_event = format!("Mouse5 up at {timestamp_ms}ms");
                }
                GestureEvent::RawDelta {
                    dx,
                    dy,
                    device,
                    timestamp_ms,
                } => {
                    snapshot.last_raw_dx = *dx;
                    snapshot.last_raw_dy = *dy;
                    snapshot.last_raw_device =
                        device.clone().unwrap_or_else(|| "unknown".to_owned());
                    snapshot.last_action = format!("raw input at {timestamp_ms}ms");
                }
                GestureEvent::Timeout { timestamp_ms } => {
                    snapshot.last_action = format!("watchdog timeout at {timestamp_ms}ms");
                }
                GestureEvent::Cancel { reason, .. } => {
                    snapshot.last_action = "cancel".to_owned();
                    snapshot.last_error = reason.clone();
                }
            }
        });
    }

    pub fn record_outcome(&self, outcome: &GestureOutcome) {
        self.update(|snapshot| {
            snapshot.last_gesture_outcome = match outcome {
                GestureOutcome::None => "none".to_owned(),
                GestureOutcome::ClickTaskView => "click -> Task View toggle".to_owned(),
                GestureOutcome::BeginDrag {
                    progress,
                    direction_hint,
                    dx,
                    dy,
                } => format!(
                    "begin drag {} progress {:.3}, dx {}, dy {}",
                    direction_text(*direction_hint),
                    progress,
                    dx,
                    dy
                ),
                GestureOutcome::UpdateDrag { progress, dx, dy } => {
                    format!("drag update progress {:.3}, dx {}, dy {}", progress, dx, dy)
                }
                GestureOutcome::Commit(direction) => {
                    format!("commit {}", direction_text(*direction))
                }
                GestureOutcome::CancelDrag(reason) => format!("cancel drag: {reason}"),
            };
        });
    }

    pub fn record_provider_state(
        &self,
        active_provider: &str,
        native: DragProviderHealth,
        overlay: DragProviderHealth,
        last_error: Option<&str>,
    ) {
        self.update(|snapshot| {
            snapshot.active_provider = active_provider.to_owned();
            snapshot.native_ready = native.ready;
            snapshot.native_reason = native.reason;
            snapshot.overlay_ready = overlay.ready;
            snapshot.overlay_reason = overlay.reason;
            snapshot.last_provider_error = last_error.unwrap_or("none").to_owned();
        });
    }

    pub fn record_task_view_guess(&self, open_guess: bool) {
        self.update(|snapshot| {
            snapshot.task_view_open_guess = open_guess;
            snapshot.last_action = if open_guess {
                "Task View opened by click".to_owned()
            } else {
                "Task View closed by click".to_owned()
            };
        });
    }

    pub fn record_error(&self, error: impl Into<String>) {
        self.update(|snapshot| {
            snapshot.last_error = error.into();
        });
    }

    pub fn show_window(&self) {
        if self
            .window_open
            .compare_exchange(false, true, Ordering::SeqCst, Ordering::SeqCst)
            .is_err()
        {
            return;
        }

        let state = self.state.clone();
        let window_open = self.window_open.clone();
        thread::spawn(move || {
            let options = eframe::NativeOptions {
                viewport: egui::ViewportBuilder::default()
                    .with_inner_size([560.0, 500.0])
                    .with_min_inner_size([440.0, 360.0])
                    .with_resizable(true),
                ..Default::default()
            };
            let result = eframe::run_native(
                "Mouse5 Diagnostics",
                options,
                Box::new(|_cc| Box::new(DiagnosticsApp { state })),
            );
            if let Err(error) = result {
                tracing::error!("diagnostics window failed: {error}");
            }
            window_open.store(false, Ordering::SeqCst);
        });
    }

    fn update(&self, update: impl FnOnce(&mut DiagnosticsSnapshot)) {
        update(&mut self.state.lock());
    }
}

struct DiagnosticsApp {
    state: Arc<Mutex<DiagnosticsSnapshot>>,
}

impl eframe::App for DiagnosticsApp {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        ctx.request_repaint_after(std::time::Duration::from_millis(250));
        let snapshot = self.state.lock().clone();

        egui::CentralPanel::default().show(ctx, |ui| {
            ui.heading("Mouse5 Diagnostics");
            ui.add_space(8.0);

            egui::Grid::new("diagnostics_grid")
                .num_columns(2)
                .spacing([18.0, 8.0])
                .striped(true)
                .show(ui, |ui| {
                    row_bool(ui, "Enabled", snapshot.enabled);
                    row(ui, "Active provider", &snapshot.active_provider);
                    row_bool(ui, "Native ready", snapshot.native_ready);
                    row(ui, "Native status", &snapshot.native_reason);
                    row_bool(ui, "Visual fallback", snapshot.overlay_ready);
                    row(ui, "Visual fallback status", &snapshot.overlay_reason);
                    row(ui, "Provider error", &snapshot.last_provider_error);
                    row(ui, "Button", &snapshot.last_button_event);
                    row(
                        ui,
                        "Raw delta",
                        &format!("dx {}, dy {}", snapshot.last_raw_dx, snapshot.last_raw_dy),
                    );
                    row(ui, "Raw device", &snapshot.last_raw_device);
                    row(ui, "Outcome", &snapshot.last_gesture_outcome);
                    row_bool(ui, "Task View guess", snapshot.task_view_open_guess);
                    row(ui, "Last action", &snapshot.last_action);
                    row(ui, "Last error", &snapshot.last_error);
                    row(ui, "Event count", &snapshot.event_count.to_string());
                    row(ui, "Config", &snapshot.config_path);
                });
        });
    }
}

fn row(ui: &mut egui::Ui, label: &str, value: &str) {
    ui.label(label);
    ui.label(value);
    ui.end_row();
}

fn row_bool(ui: &mut egui::Ui, label: &str, value: bool) {
    ui.label(label);
    let text = if value { "yes" } else { "no" };
    let color = if value {
        egui::Color32::from_rgb(68, 168, 96)
    } else {
        egui::Color32::from_rgb(210, 95, 86)
    };
    ui.colored_label(color, text);
    ui.end_row();
}

fn direction_text(direction: Direction) -> &'static str {
    match direction {
        Direction::Left => "left",
        Direction::Right => "right",
    }
}
