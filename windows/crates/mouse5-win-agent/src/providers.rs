use anyhow::{anyhow, Result};
use mouse5_win_core::{
    Contact, ContactFrame, Direction, DragProvider, DragProviderError, DragProviderHealth,
    ProviderEvent,
};
use mouse5_win_driver_client::TouchpadDriverClient;

use crate::send_input;

const TOUCH_ORIGIN_X: i32 = 16_000;
const TOUCH_ORIGIN_Y: i32 = 16_000;
const TOUCH_Y_OFFSETS: [i32; 4] = [-1_200, -400, 400, 1_200];
const RAW_TO_TOUCH_SCALE: i32 = 12;
const MAX_TOUCH_DELTA: i32 = 14_000;
const NATIVE_PROVIDER_NAME: &str = "native_touchpad";
const SHORTCUT_PROVIDER_NAME: &str = "shortcut";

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
    last_touch_dx: i32,
    frame_timestamp: u32,
}

impl NativeTouchpadProvider {
    pub fn new() -> Self {
        let client = TouchpadDriverClient::open_default().ok();
        Self {
            client,
            last_touch_dx: 0,
            frame_timestamp: 0,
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

    fn begin_drag(&mut self) -> Result<(), DragProviderError> {
        self.frame_timestamp = 0;
        self.last_touch_dx = 0;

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

        self.send_touch_delta(0, true)
    }

    fn update_drag(&mut self, raw_dx: i32) -> Result<(), DragProviderError> {
        self.send_touch_delta(raw_dx_to_touch_dx(raw_dx), true)
    }

    fn end_drag(&mut self) -> Result<(), DragProviderError> {
        let result = self.send_touch_delta(self.last_touch_dx, false);
        let _ = self.reset();
        self.last_touch_dx = 0;
        result
    }

    fn send_touch_delta(
        &mut self,
        touch_dx: i32,
        tip: bool,
    ) -> Result<(), DragProviderError> {
        self.last_touch_dx = touch_dx;
        self.frame_timestamp = self.frame_timestamp.saturating_add(1);
        let frame = contact_frame(touch_dx, tip, self.frame_timestamp);
        self.ensure_client()?.submit_frame(&frame).map_err(|error| {
            self.client = None;
            DragProviderError::Failed {
                provider: NATIVE_PROVIDER_NAME,
                reason: error.to_string(),
            }
        })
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
            ProviderEvent::Begin { .. } => self.begin_drag(),
            ProviderEvent::Update { dx, .. } => self.update_drag(dx),
            ProviderEvent::Commit(_) | ProviderEvent::Cancel(_) => self.end_drag(),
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

fn clamp_touch_coord(value: i32) -> u16 {
    value.clamp(0, 32_767) as u16
}

fn raw_dx_to_touch_dx(raw_dx: i32) -> i32 {
    raw_dx
        .saturating_mul(RAW_TO_TOUCH_SCALE)
        .clamp(-MAX_TOUCH_DELTA, MAX_TOUCH_DELTA)
}

fn contact_frame(touch_dx: i32, tip: bool, timestamp: u32) -> ContactFrame {
    let x = clamp_touch_coord(TOUCH_ORIGIN_X + touch_dx);
    let contacts = TOUCH_Y_OFFSETS
        .into_iter()
        .enumerate()
        .map(|(idx, offset)| Contact {
            id: idx as u8,
            tip,
            confidence: true,
            x,
            y: clamp_touch_coord(TOUCH_ORIGIN_Y + offset),
            timestamp,
        })
        .collect();
    ContactFrame::with_contacts(contacts)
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

    #[test]
    fn raw_delta_maps_to_bounded_touchpad_delta() {
        assert_eq!(raw_dx_to_touch_dx(0), 0);
        assert_eq!(raw_dx_to_touch_dx(100), 1_200);
        assert_eq!(raw_dx_to_touch_dx(-100), -1_200);
        assert_eq!(raw_dx_to_touch_dx(10_000), MAX_TOUCH_DELTA);
        assert_eq!(raw_dx_to_touch_dx(-10_000), -MAX_TOUCH_DELTA);
    }

    #[test]
    fn touchpad_frame_uses_four_stable_contacts() {
        let frame = contact_frame(1_200, true, 9);
        assert_eq!(frame.contacts.len(), 4);
        assert!(frame.contacts.iter().all(|contact| contact.tip));
        assert!(frame.contacts.iter().all(|contact| contact.confidence));
        assert!(frame.contacts.iter().all(|contact| contact.x == 17_200));
        assert_eq!(frame.contacts[0].id, 0);
        assert_eq!(frame.contacts[3].id, 3);
        assert_eq!(frame.contacts[0].timestamp, 9);
    }
}
