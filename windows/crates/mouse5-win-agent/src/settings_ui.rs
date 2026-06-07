#![allow(dead_code)]

use mouse5_win_core::Config;

#[derive(Debug, Clone)]
pub struct DiagnosticsSnapshot {
    pub enabled: bool,
    pub active_provider: String,
    pub native_health: String,
    pub overlay_health: String,
    pub last_provider_error: Option<String>,
    pub config_path: String,
}

impl DiagnosticsSnapshot {
    pub fn from_config(_config: &Config, config_path: impl Into<String>) -> Self {
        Self {
            enabled: true,
            active_provider: "none".to_owned(),
            native_health: "unknown until agent starts".to_owned(),
            overlay_health: "screenshot overlay removed; shortcut fallback only".to_owned(),
            last_provider_error: None,
            config_path: config_path.into(),
        }
    }
}

#[derive(Debug, Clone)]
pub struct SettingsModel {
    pub config: Config,
    pub diagnostics: DiagnosticsSnapshot,
}

impl SettingsModel {
    pub fn new(config: Config, diagnostics: DiagnosticsSnapshot) -> Self {
        Self {
            config,
            diagnostics,
        }
    }
}
