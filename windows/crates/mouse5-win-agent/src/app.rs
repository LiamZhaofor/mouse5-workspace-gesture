use std::sync::mpsc::{self, Receiver};
use std::thread;
use std::time::{Duration, Instant};

use anyhow::Result;
use mouse5_win_core::{Config, GestureEvent, GestureOutcome, GestureStateMachine};
use tracing::{error, info, warn};
use windows::Win32::Foundation::HWND;

use crate::config_store::ConfigStore;
use crate::diagnostics::DiagnosticsHandle;
use crate::input::{InputEvent, InputRuntime};
use crate::providers::ProviderChain;
use crate::send_input;
use crate::tray::TrayIcon;

const WORKER_TICK_INTERVAL: Duration = Duration::from_millis(8);

pub struct AgentApp {
    config_store: ConfigStore,
    config: Config,
}

impl AgentApp {
    pub fn new(config_store: ConfigStore, config: Config) -> Result<Self> {
        Ok(Self {
            config_store,
            config: config.sanitized(),
        })
    }

    pub fn run(&mut self) -> Result<()> {
        self.config_store.save(&self.config)?;
        let (sender, receiver) = mpsc::channel();
        let runtime = InputRuntime::install(sender, self.config.input.button)?;
        let _tray = TrayIcon::install(runtime.hwnd())?;
        let diagnostics = DiagnosticsHandle::new(self.config_store.path().display().to_string());

        info!(
            "Mouse5 Workspace Gesture started; config={}",
            self.config_store.path().display()
        );
        spawn_event_worker(receiver, self.config.clone(), diagnostics);
        runtime.message_loop();
        Ok(())
    }
}

fn spawn_event_worker(
    receiver: Receiver<InputEvent>,
    config: Config,
    diagnostics: DiagnosticsHandle,
) {
    thread::spawn(move || {
        let mut worker = AgentWorker::new(config, diagnostics);
        worker.run(receiver);
    });
}

struct AgentWorker {
    enabled: bool,
    task_view_open_guess: bool,
    last_button_down: Option<Instant>,
    config: Config,
    machine: GestureStateMachine,
    providers: ProviderChain,
    diagnostics: DiagnosticsHandle,
}

impl AgentWorker {
    fn new(config: Config, diagnostics: DiagnosticsHandle) -> Self {
        Self {
            enabled: true,
            task_view_open_guess: false,
            last_button_down: None,
            machine: GestureStateMachine::new(config.clone()),
            providers: ProviderChain::new(config.clone()),
            config,
            diagnostics,
        }
    }

    fn run(&mut self, receiver: Receiver<InputEvent>) {
        self.providers.reset_contacts();
        self.refresh_provider_diagnostics();
        loop {
            match receiver.recv_timeout(WORKER_TICK_INTERVAL) {
                Ok(InputEvent::Gesture(event)) => {
                    self.handle_gesture_event(event);
                    self.tick();
                }
                Ok(InputEvent::SetEnabled(enabled)) => {
                    self.set_enabled(enabled);
                    self.tick();
                }
                Ok(InputEvent::DiagnosticsRequested) => {
                    self.show_diagnostics();
                    self.tick();
                }
                Ok(InputEvent::Shutdown) => {
                    self.providers.reset_contacts();
                    self.refresh_provider_diagnostics();
                    break;
                }
                Err(mpsc::RecvTimeoutError::Timeout) => self.tick(),
                Err(mpsc::RecvTimeoutError::Disconnected) => {
                    self.providers.reset_contacts();
                    break;
                }
            }
        }
    }

    fn tick(&mut self) {
        self.providers.tick();
        self.watchdog();
    }

    fn handle_gesture_event(&mut self, event: GestureEvent) {
        self.diagnostics.record_event(&event);

        if !self.enabled {
            return;
        }

        match &event {
            GestureEvent::ButtonDown { .. } => {
                self.last_button_down = Some(Instant::now());
            }
            GestureEvent::ButtonUp { .. } => {
                self.last_button_down = None;
            }
            _ => {}
        }

        let outcome = self.machine.handle(event);
        self.diagnostics.record_outcome(&outcome);
        self.apply_outcome(outcome);
    }

    fn apply_outcome(&mut self, outcome: GestureOutcome) {
        match outcome {
            GestureOutcome::None => {}
            GestureOutcome::ClickTaskView => {
                if let Err(error) = send_input::toggle_task_view(self.task_view_open_guess) {
                    self.diagnostics.record_error(error.to_string());
                    error!("Task View toggle failed: {error}");
                } else {
                    self.task_view_open_guess = !self.task_view_open_guess;
                    self.diagnostics
                        .record_task_view_guess(self.task_view_open_guess);
                }
            }
            GestureOutcome::BeginDrag {
                direction_hint,
                progress,
                dx,
                dy,
            } => {
                self.task_view_open_guess = false;
                self.providers.begin(direction_hint);
                self.providers.update(progress, dx, dy);
                self.refresh_provider_diagnostics();
                log_provider_state(self.providers.active_name(), self.providers.last_error());
            }
            GestureOutcome::UpdateDrag { progress, dx, dy } => {
                self.providers.update(progress, dx, dy);
                self.refresh_provider_diagnostics();
                if let Some(error) = self.providers.last_error() {
                    self.diagnostics.record_error(error.to_owned());
                    warn!("provider fallback/update issue: {error}");
                }
            }
            GestureOutcome::Commit(direction) => {
                self.providers.commit(direction);
                self.refresh_provider_diagnostics();
                if let Some(error) = self.providers.last_error() {
                    self.diagnostics.record_error(error.to_owned());
                    warn!("provider commit issue: {error}");
                }
            }
            GestureOutcome::CancelDrag(reason) => {
                self.providers.cancel(reason);
                self.refresh_provider_diagnostics();
            }
        }
    }

    fn watchdog(&mut self) {
        let Some(started) = self.last_button_down else {
            return;
        };
        if started.elapsed() >= Duration::from_millis(self.config.input.stuck_timeout_ms) {
            self.last_button_down = None;
            let timestamp_ms = started.elapsed().as_millis() as u64;
            let outcome = self.machine.handle(GestureEvent::Timeout { timestamp_ms });
            self.diagnostics.record_outcome(&outcome);
            self.apply_outcome(outcome);
            self.providers.reset_contacts();
            self.refresh_provider_diagnostics();
        }
    }

    fn set_enabled(&mut self, enabled: bool) {
        self.enabled = enabled;
        self.diagnostics.set_enabled(enabled);
        self.task_view_open_guess = false;
        self.last_button_down = None;
        self.providers.reset_contacts();
        self.machine = GestureStateMachine::new(self.config.clone());
        self.refresh_provider_diagnostics();
        info!(enabled, "gesture handling changed");
    }

    fn show_diagnostics(&self) {
        self.log_diagnostics();
        self.diagnostics.show_window();
    }

    fn log_diagnostics(&self) {
        let native = self.providers.native_health();
        info!(
            enabled = self.enabled,
            active_provider = self.providers.active_name(),
            native_ready = native.ready,
            native_reason = native.reason,
            native_frame = self.providers.native_frame_summary(),
            last_error = self.providers.last_error().unwrap_or("none"),
            "diagnostics snapshot"
        );
    }

    fn refresh_provider_diagnostics(&self) {
        self.diagnostics.record_provider_state(
            self.providers.active_name(),
            self.providers.native_health(),
            self.providers.native_frame_summary(),
            self.providers.last_error(),
        );
    }
}

impl Drop for AgentWorker {
    fn drop(&mut self) {
        self.providers.reset_contacts();
    }
}

fn log_provider_state(active: &'static str, error: Option<&str>) {
    if let Some(error) = error {
        warn!("drag provider active={active}, previous_error={error}");
    } else {
        info!("drag provider active={active}");
    }
}

#[allow(dead_code)]
fn _post_close(_hwnd: HWND) {}
