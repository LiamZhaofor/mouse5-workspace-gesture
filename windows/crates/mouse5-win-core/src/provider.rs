use crate::gesture::Direction;
use thiserror::Error;

#[derive(Debug, Clone, PartialEq)]
pub enum ProviderEvent {
    Begin { direction_hint: Direction },
    Update { progress: f32, dx: i32, dy: i32 },
    Commit(Direction),
    Cancel(String),
}

pub trait DragProvider {
    fn name(&self) -> &'static str;
    fn health(&self) -> DragProviderHealth;
    fn handle(&mut self, event: ProviderEvent) -> Result<(), DragProviderError>;
}

#[derive(Debug, Clone, PartialEq)]
pub struct DragProviderHealth {
    pub ready: bool,
    pub reason: String,
}

impl DragProviderHealth {
    pub fn ready() -> Self {
        Self {
            ready: true,
            reason: "ready".to_owned(),
        }
    }

    pub fn unavailable(reason: impl Into<String>) -> Self {
        Self {
            ready: false,
            reason: reason.into(),
        }
    }
}

#[derive(Debug, Error)]
pub enum DragProviderError {
    #[error("{provider} unavailable: {reason}")]
    Unavailable {
        provider: &'static str,
        reason: String,
    },
    #[error("{provider} failed: {reason}")]
    Failed {
        provider: &'static str,
        reason: String,
    },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Contact {
    pub id: u8,
    pub tip: bool,
    pub confidence: bool,
    pub x: u16,
    pub y: u16,
    pub timestamp: u32,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ContactFrame {
    pub contacts: Vec<Contact>,
}

impl ContactFrame {
    pub const MAX_CONTACTS: usize = 4;

    pub fn empty() -> Self {
        Self { contacts: vec![] }
    }

    pub fn with_contacts(mut contacts: Vec<Contact>) -> Self {
        contacts.truncate(Self::MAX_CONTACTS);
        Self { contacts }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DriverStatus {
    pub version: u32,
    pub vhf_ready: bool,
    pub touchpad_enumerated: bool,
    pub last_error: u32,
    pub input_mode: u32,
    pub surface_switch: bool,
    pub button_switch: bool,
    pub submitted_frames: u32,
    pub reset_frames: u32,
    pub feature_get_count: u32,
    pub feature_set_count: u32,
    pub last_feature_report_id: u32,
    pub last_input_scan_time: u32,
    pub last_input_contact_count: u32,
    pub last_input_tip_mask: u32,
}

impl DriverStatus {
    pub fn ready(&self) -> bool {
        self.vhf_ready && self.touchpad_enumerated && self.last_error == 0
    }
}
