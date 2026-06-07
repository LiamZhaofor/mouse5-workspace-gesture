use std::fs;
use std::path::PathBuf;

use anyhow::{Context, Result};
use mouse5_win_core::Config;

const CONFIG_FILE: &str = "config.toml";

#[derive(Debug, Clone)]
pub struct ConfigStore {
    path: PathBuf,
}

impl Default for ConfigStore {
    fn default() -> Self {
        let path = std::env::var_os("LOCALAPPDATA")
            .map(PathBuf::from)
            .unwrap_or_else(|| PathBuf::from("."))
            .join("Mouse5WorkspaceGesture")
            .join(CONFIG_FILE);
        Self { path }
    }
}

impl ConfigStore {
    pub fn path(&self) -> &PathBuf {
        &self.path
    }

    pub fn load_or_default(&self) -> Result<Config> {
        if !self.path.exists() {
            return Ok(Config::default());
        }
        let text = fs::read_to_string(&self.path)
            .with_context(|| format!("failed to read {}", self.path.display()))?;
        let config: Config = toml::from_str(&text)
            .with_context(|| format!("failed to parse {}", self.path.display()))?;
        Ok(config.sanitized())
    }

    pub fn save(&self, config: &Config) -> Result<()> {
        if let Some(parent) = self.path.parent() {
            fs::create_dir_all(parent)
                .with_context(|| format!("failed to create {}", parent.display()))?;
        }
        let text = toml::to_string_pretty(config)?;
        fs::write(&self.path, text)
            .with_context(|| format!("failed to write {}", self.path.display()))
    }
}
