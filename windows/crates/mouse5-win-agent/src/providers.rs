use anyhow::{anyhow, Result};
use mouse5_win_core::{
    Contact, ContactFrame, Direction, DragProvider, DragProviderError, DragProviderHealth,
    ProviderEvent,
};
use mouse5_win_driver_client::TouchpadDriverClient;

use crate::send_input;

pub struct ProviderChain {
    native: NativeTouchpadProvider,
    shortcut: ShortcutProvider,
    active: ActiveProvider,
    last_error: Option<String>,
}

impl ProviderChain {
    pub fn new() -> Self {
        Self {
            native: NativeTouchpadProvider::new(),
            shortcut: ShortcutProvider,
            active: ActiveProvider::None,
            last_error: None,
        }
    }

    pub fn last_error(&self) -> Option<&str> {
        self.last_error.as_deref()
    }

    pub fn native_health(&self) -> DragProviderHealth {
        self.native.health()
    }

    pub fn overlay_health(&self) -> DragProviderHealth {
        DragProviderHealth::unavailable("screenshot overlay removed; shortcut fallback only")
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
        if self.try_provider(ActiveProvider::Native, event.clone()) {
            return;
        }
        let _ = self.try_provider(ActiveProvider::Shortcut, event);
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

    fn dispatch_active(&mut self, event: ProviderEvent) -> bool {
        match self.active {
            ActiveProvider::None => false,
            provider => self.try_provider(provider, event),
        }
    }

    fn fallback_after_failure(&mut self, event: ProviderEvent) {
        match self.active {
            ActiveProvider::Native => {
                let _ = self.try_provider(ActiveProvider::Shortcut, event);
            }
            ActiveProvider::Shortcut | ActiveProvider::None => {}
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
}

#[derive(Debug, Copy, Clone, Eq, PartialEq)]
enum ActiveProvider {
    None,
    Native,
    Shortcut,
}

pub struct NativeTouchpadProvider {
    client: Option<TouchpadDriverClient>,
    origin_x: u16,
    origin_y: u16,
    last_dx: i32,
}

impl NativeTouchpadProvider {
    pub fn new() -> Self {
        let client = TouchpadDriverClient::open_default().ok();
        Self {
            client,
            origin_x: 16_000,
            origin_y: 16_000,
            last_dx: 0,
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
                provider: self.name(),
                reason: "driver device not open".to_owned(),
            })
    }

    fn send_contacts(&mut self, dx: i32, tip: bool) -> Result<(), DragProviderError> {
        self.last_dx = dx;
        let origin_x = self.origin_x;
        let origin_y = self.origin_y;
        let x = clamp_touch_coord(origin_x as i32 + dx);
        let offsets = [-1_200, -400, 400, 1_200];
        let contacts = offsets
            .into_iter()
            .enumerate()
            .map(|(idx, offset)| Contact {
                id: idx as u8,
                tip,
                confidence: true,
                x,
                y: clamp_touch_coord(origin_y as i32 + offset),
                timestamp: 0,
            })
            .collect();
        let frame = ContactFrame::with_contacts(contacts);
        self.ensure_client()?
            .submit_frame(&frame)
            .map_err(|error| DragProviderError::Failed {
                provider: self.name(),
                reason: error.to_string(),
            })
    }
}

impl DragProvider for NativeTouchpadProvider {
    fn name(&self) -> &'static str {
        "native_touchpad"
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
            ProviderEvent::Begin { .. } => self.send_contacts(0, true),
            ProviderEvent::Update { dx, .. } => self.send_contacts(dx * 12, true),
            ProviderEvent::Commit(_) | ProviderEvent::Cancel(_) => {
                let result = self.send_contacts(self.last_dx * 12, false);
                let _ = self.reset();
                result
            }
        }
    }
}

pub struct ShortcutProvider;

impl DragProvider for ShortcutProvider {
    fn name(&self) -> &'static str {
        "shortcut"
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

fn clamp_touch_coord(value: i32) -> u16 {
    value.clamp(0, 32_767) as u16
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn touch_coordinates_are_clamped() {
        assert_eq!(clamp_touch_coord(-1), 0);
        assert_eq!(clamp_touch_coord(10), 10);
        assert_eq!(clamp_touch_coord(40_000), 32_767);
    }
}
