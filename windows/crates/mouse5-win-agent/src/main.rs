#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod app;
mod config_store;
mod diagnostics;
mod input;
mod providers;
mod send_input;
mod settings_ui;
mod tray;

use anyhow::Result;
use app::AgentApp;
use config_store::ConfigStore;
use tracing_subscriber::EnvFilter;

fn main() -> Result<()> {
    tracing_subscriber::fmt()
        .with_env_filter(
            EnvFilter::from_default_env().add_directive("mouse5_win_agent=info".parse()?),
        )
        .init();

    let config_store = ConfigStore::default();
    let config = config_store.load_or_default()?;
    let mut app = AgentApp::new(config_store, config)?;
    app.run()
}
