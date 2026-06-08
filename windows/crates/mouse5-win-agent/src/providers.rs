use std::time::{Duration, Instant};

use anyhow::{anyhow, Result};
use mouse5_win_core::{
    native_contact_frame_with_origin, native_next_touch_dx, native_raw_dx_to_touch_dx,
    native_touch_origin_x_for_direction, Config, Direction, DragProvider, DragProviderError,
    DragProviderHealth, DragProviderKind, NativeTouchpadConfig, ProviderEvent,
};
use mouse5_win_driver_client::TouchpadDriverClient;

use crate::send_input;

const NATIVE_PROVIDER_NAME: &str = "native_touchpad";
const SHORTCUT_PROVIDER_NAME: &str = "shortcut";

pub struct ProviderChain {
    native: NativeTouchpadProvider,
    shortcut: ShortcutProvider,
    active: ActiveProvider,
    preferred: ActiveProvider,
    fallback_order: Vec<ActiveProvider>,
    last_error: Option<String>,
}

impl ProviderChain {
    pub fn new(config: Config) -> Self {
        let config = config.sanitized();
        Self {
            native: NativeTouchpadProvider::new(config.native_touchpad),
            shortcut: ShortcutProvider,
            active: ActiveProvider::None,
            preferred: active_provider_from_kind(config.actions.preferred_drag_provider),
            fallback_order: config
                .actions
                .fallback_order
                .into_iter()
                .map(active_provider_from_kind)
                .collect(),
            last_error: None,
        }
    }

    pub fn last_error(&self) -> Option<&str> {
        self.last_error.as_deref()
    }

    pub fn native_health(&self) -> DragProviderHealth {
        self.native.health()
    }

    pub fn native_frame_summary(&self) -> String {
        self.native.frame_summary()
    }

    pub fn active_name(&self) -> &'static str {
        match self.active {
            ActiveProvider::None => "none",
            ActiveProvider::Native => self.native.name(),
            ActiveProvider::Shortcut => self.shortcut.name(),
        }
    }

    pub fn begin(&mut self, direction_hint: Direction) {
        self.last_error = None;
        let event = ProviderEvent::Begin { direction_hint };
        for provider in self.provider_order() {
            if self.try_provider(provider, event.clone()) {
                return;
            }
        }
    }

    pub fn update(&mut self, progress: f32, dx: i32, dy: i32) {
        let event = ProviderEvent::Update { progress, dx, dy };
        if !self.dispatch_active(event.clone()) {
            self.fallback_after_failure(event);
        }
    }

    pub fn commit(&mut self, direction: Direction) {
        let event = ProviderEvent::Commit(direction);
        if !self.dispatch_active(event.clone()) {
            self.fallback_after_failure(event);
        }
        self.active = ActiveProvider::None;
    }

    pub fn cancel(&mut self, reason: impl Into<String>) {
        let event = ProviderEvent::Cancel(reason.into());
        let _ = self.dispatch_active(event);
        self.active = ActiveProvider::None;
    }

    pub fn reset_contacts(&mut self) {
        let _ = self.native.reset();
        self.active = ActiveProvider::None;
    }

    pub fn tick(&mut self) {
        if matches!(self.active, ActiveProvider::Native) {
            if let Err(error) = self.native.tick() {
                self.last_error = Some(error.to_string());
            }
        }
    }

    fn dispatch_active(&mut self, event: ProviderEvent) -> bool {
        match self.active {
            ActiveProvider::None => false,
            provider => self.try_provider(provider, event),
        }
    }

    fn fallback_after_failure(&mut self, event: ProviderEvent) {
        for provider in self.provider_order() {
            if provider != self.active && self.try_provider(provider, event.clone()) {
                return;
            }
        }
    }

    fn try_provider(&mut self, provider: ActiveProvider, event: ProviderEvent) -> bool {
        let result = match provider {
            ActiveProvider::None => Err(DragProviderError::Unavailable {
                provider: "none",
                reason: "no active provider".to_owned(),
            }),
            ActiveProvider::Native => self.native.handle(event),
            ActiveProvider::Shortcut => self.shortcut.handle(event),
        };
        match result {
            Ok(()) => {
                self.active = provider;
                true
            }
            Err(error) => {
                self.last_error = Some(error.to_string());
                false
            }
        }
    }

    fn provider_order(&self) -> Vec<ActiveProvider> {
        let mut providers = Vec::with_capacity(self.fallback_order.len() + 2);
        push_unique_provider(&mut providers, self.preferred);
        for provider in &self.fallback_order {
            push_unique_provider(&mut providers, *provider);
        }
        push_unique_provider(&mut providers, ActiveProvider::Shortcut);
        providers
    }
}

#[derive(Debug, Copy, Clone, Eq, PartialEq)]
enum ActiveProvider {
    None,
    Native,
    Shortcut,
}

fn active_provider_from_kind(kind: DragProviderKind) -> ActiveProvider {
    match kind {
        DragProviderKind::NativeTouchpad | DragProviderKind::Overlay => ActiveProvider::Native,
        DragProviderKind::Shortcut => ActiveProvider::Shortcut,
    }
}

fn push_unique_provider(providers: &mut Vec<ActiveProvider>, provider: ActiveProvider) {
    if provider != ActiveProvider::None && !providers.contains(&provider) {
        providers.push(provider);
    }
}

pub struct NativeTouchpadProvider {
    client: Option<TouchpadDriverClient>,
    config: NativeTouchpadConfig,
    last_touch_dx: i32,
    target_touch_dx: i32,
    last_raw_dx: i32,
    origin_x: i32,
    frame_timestamp: u32,
    last_frame_at: Option<Instant>,
    last_frame_interval_ms: Option<u128>,
    last_tip: bool,
    last_phase: &'static str,
}

impl NativeTouchpadProvider {
    pub fn new(config: NativeTouchpadConfig) -> Self {
        let client = TouchpadDriverClient::open_default().ok();
        Self {
            client,
            config,
            last_touch_dx: 0,
            target_touch_dx: 0,
            last_raw_dx: 0,
            origin_x: mouse5_win_core::native_touchpad::TOUCH_ORIGIN_X,
            frame_timestamp: 0,
            last_frame_at: None,
            last_frame_interval_ms: None,
            last_tip: false,
            last_phase: "idle",
        }
    }

    pub fn reset(&mut self) -> Result<()> {
        let Some(client) = self.client.as_ref() else {
            return Ok(());
        };
        client.reset_contacts().map_err(|error| anyhow!(error))
    }

    fn ensure_client(&mut self) -> Result<&TouchpadDriverClient, DragProviderError> {
        if self.client.is_none() {
            self.client = TouchpadDriverClient::open_default().ok();
        }
        self.client
            .as_ref()
            .ok_or_else(|| DragProviderError::Unavailable {
                provider: NATIVE_PROVIDER_NAME,
                reason: "driver device not open".to_owned(),
            })
    }

    fn begin_drag(&mut self, direction_hint: Direction) -> Result<(), DragProviderError> {
        self.frame_timestamp = 0;
        self.last_touch_dx = 0;
        self.target_touch_dx = 0;
        self.last_raw_dx = 0;
        self.origin_x = native_touch_origin_x_for_direction(direction_hint);
        self.last_frame_at = None;
        self.last_frame_interval_ms = None;
        self.last_phase = "begin";

        {
            let client = self.ensure_client()?;
            let status = client
                .get_status()
                .map_err(|error| DragProviderError::Unavailable {
                    provider: NATIVE_PROVIDER_NAME,
                    reason: error.to_string(),
                })?;
            if !status.ready() {
                return Err(DragProviderError::Unavailable {
                    provider: NATIVE_PROVIDER_NAME,
                    reason: format!(
                        "version={}, vhf_ready={}, touchpad_enumerated={}, last_error=0x{:08x}",
                        status.version,
                        status.vhf_ready,
                        status.touchpad_enumerated,
                        status.last_error
                    ),
                });
            }
            client
                .reset_contacts()
                .map_err(|error| DragProviderError::Failed {
                    provider: NATIVE_PROVIDER_NAME,
                    reason: error.to_string(),
                })?;
        }

        self.send_touch_delta_now(0, true, "begin")
    }

    fn update_drag(&mut self, raw_dx: i32) -> Result<(), DragProviderError> {
        self.last_raw_dx = raw_dx;
        self.target_touch_dx = self.raw_dx_to_live_touch_dx(raw_dx);
        self.send_touch_frame_if_due("update")
    }

    fn end_drag(&mut self, phase: &'static str) -> Result<(), DragProviderError> {
        let result = self.send_touch_delta_now(self.last_touch_dx, false, phase);
        self.last_touch_dx = 0;
        self.target_touch_dx = 0;
        self.last_raw_dx = 0;
        self.last_frame_at = None;
        result
    }

    fn tick(&mut self) -> Result<(), DragProviderError> {
        self.send_touch_frame_if_due("update")
    }

    fn send_touch_frame_if_due(&mut self, phase: &'static str) -> Result<(), DragProviderError> {
        let first_move_after_begin = self.frame_timestamp <= 1 && self.target_touch_dx != 0;
        if !first_move_after_begin
            && self
                .last_frame_at
                .is_some_and(|sent_at| sent_at.elapsed() < self.frame_interval())
        {
            return Ok(());
        }

        let next = self.next_touch_dx();
        if next == self.last_touch_dx && !self.last_tip {
            return Ok(());
        }
        let phase = if next == self.last_touch_dx {
            "keepalive"
        } else {
            phase
        };
        self.send_touch_delta_now(next, true, phase)
    }

    fn next_touch_dx(&self) -> i32 {
        let remaining = self.target_touch_dx - self.last_touch_dx;
        if remaining.abs() <= self.config.max_step_per_frame {
            self.target_touch_dx
        } else {
            native_next_touch_dx(self.last_touch_dx, self.target_touch_dx, &self.config)
        }
    }

    fn raw_dx_to_live_touch_dx(&self, raw_dx: i32) -> i32 {
        native_raw_dx_to_touch_dx(raw_dx, &self.config)
    }

    fn frame_interval(&self) -> Duration {
        Duration::from_millis(self.config.frame_interval_ms)
    }

    fn send_touch_delta_now(
        &mut self,
        touch_dx: i32,
        tip: bool,
        phase: &'static str,
    ) -> Result<(), DragProviderError> {
        self.last_touch_dx = touch_dx;
        self.frame_timestamp = self.frame_timestamp.saturating_add(1);
        let frame =
            native_contact_frame_with_origin(self.origin_x, touch_dx, tip, self.frame_timestamp);
        let now = Instant::now();
        let frame_interval_ms = self
            .last_frame_at
            .map(|sent_at| now.duration_since(sent_at).as_millis());
        let result = self.ensure_client()?.submit_frame(&frame).map_err(|error| {
            self.client = None;
            DragProviderError::Failed {
                provider: NATIVE_PROVIDER_NAME,
                reason: error.to_string(),
            }
        });
        if result.is_ok() {
            self.last_frame_at = Some(now);
            self.last_frame_interval_ms = frame_interval_ms;
            self.last_tip = tip;
            self.last_phase = phase;
        }
        result
    }

    fn frame_summary(&self) -> String {
        if self.frame_timestamp == 0 {
            return "no native frame submitted yet".to_owned();
        }
        let interval = self
            .last_frame_interval_ms
            .map(|value| value.to_string())
            .unwrap_or_else(|| "first".to_owned());
        format!(
            "phase={}, raw_dx={}, target_touch_dx={}, sent_touch_dx={}, origin_x={}, tip={}, frame={}, interval_ms={}",
            self.last_phase,
            self.last_raw_dx,
            self.target_touch_dx,
            self.last_touch_dx,
            self.origin_x,
            self.last_tip,
            self.frame_timestamp,
            interval
        )
    }
}

impl DragProvider for NativeTouchpadProvider {
    fn name(&self) -> &'static str {
        NATIVE_PROVIDER_NAME
    }

    fn health(&self) -> DragProviderHealth {
        let Some(client) = self.client.as_ref() else {
            return DragProviderHealth::unavailable("driver device is not open");
        };
        match client.get_status() {
            Ok(status) if status.ready() => DragProviderHealth::ready(),
            Ok(status) => DragProviderHealth::unavailable(format!(
                "version={}, vhf_ready={}, touchpad_enumerated={}, last_error={}",
                status.version, status.vhf_ready, status.touchpad_enumerated, status.last_error
            )),
            Err(error) => DragProviderHealth::unavailable(error.to_string()),
        }
    }

    fn handle(&mut self, event: ProviderEvent) -> Result<(), DragProviderError> {
        match event {
            ProviderEvent::Begin { direction_hint } => self.begin_drag(direction_hint),
            ProviderEvent::Update { dx, .. } => self.update_drag(dx),
            ProviderEvent::Commit(_) => self.end_drag("commit-up"),
            ProviderEvent::Cancel(_) => self.end_drag("cancel-up"),
        }
    }
}

pub struct ShortcutProvider;

impl DragProvider for ShortcutProvider {
    fn name(&self) -> &'static str {
        SHORTCUT_PROVIDER_NAME
    }

    fn health(&self) -> DragProviderHealth {
        DragProviderHealth::ready()
    }

    fn handle(&mut self, event: ProviderEvent) -> Result<(), DragProviderError> {
        if let ProviderEvent::Commit(direction) = event {
            send_input::switch_desktop(direction).map_err(|error| DragProviderError::Failed {
                provider: self.name(),
                reason: error.to_string(),
            })?;
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn raw_delta_maps_to_bounded_touchpad_delta() {
        let provider = NativeTouchpadProvider::new(NativeTouchpadConfig::default());
        assert_eq!(provider.raw_dx_to_live_touch_dx(0), 0);
        assert_eq!(provider.raw_dx_to_live_touch_dx(100), 2_000);
        assert_eq!(provider.raw_dx_to_live_touch_dx(-100), -2_000);
        assert_eq!(provider.raw_dx_to_live_touch_dx(10_000), 20_000);
        assert_eq!(provider.raw_dx_to_live_touch_dx(-10_000), -20_000);
    }

    #[test]
    fn next_touch_frame_tracks_target_when_step_allows() {
        let mut config = NativeTouchpadConfig::default();
        config.max_step_per_frame = 14_000;
        let mut provider = NativeTouchpadProvider::new(config);
        provider.target_touch_dx = 9_000;
        assert_eq!(provider.next_touch_dx(), 9_000);
    }

    #[test]
    fn next_touch_frame_respects_small_step_limit() {
        let mut config = NativeTouchpadConfig::default();
        config.max_step_per_frame = 500;
        let mut provider = NativeTouchpadProvider::new(config);
        provider.target_touch_dx = 9_000;
        assert_eq!(provider.next_touch_dx(), 500);
    }
}
