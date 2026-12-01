//! Persistent configuration (appearance + AI).
//!
//! Config is stored as JSON at `phcat_config.json` next to the executable.
//! Loaded at startup by `StateRes`/main; saved when the user changes a
//! setting in the Settings window.

use serde::{Deserialize, Serialize};
use std::path::Path;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Appearance {
    /// UI scale factor (1.0 = 100%).
    pub ui_scale: f32,
    /// Panel transparency 0.0 (opaque) .. 1.0 (fully transparent).
    pub panel_alpha: f32,
    /// Show the debug region overlay.
    pub show_regions: bool,
}

impl Default for Appearance {
    fn default() -> Self {
        Self {
            ui_scale: 1.0,
            panel_alpha: 0.12, // ~88% opaque
            show_regions: false,
        }
    }
}

/// AI configuration: which `Ai` impl to use and its parameters.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AiConfig {
    /// One of: "player", "llm", "scripted", "rule".
    pub mode: String,
    /// Base URL for OpenAI-compatible endpoint (used when mode="llm").
    pub base_url: String,
    /// Model name (used when mode="llm").
    pub model: String,
    /// API key (used when mode="llm").
    pub api_key: String,
    /// Request timeout in seconds (used when mode="llm").
    pub timeout_secs: u64,
}

impl Default for AiConfig {
    fn default() -> Self {
        Self {
            mode: "player".to_string(),
            base_url: "http://127.0.0.1:1234/v1".to_string(),
            model: "local-model".to_string(),
            api_key: String::new(),
            timeout_secs: 30,
        }
    }
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct Config {
    pub appearance: Appearance,
    pub ai: AiConfig,
}

impl Config {
    fn path() -> std::path::PathBuf {
        Path::new("phcat_config.json").to_path_buf()
    }

    pub fn load() -> Self {
        let p = Self::path();
        match std::fs::read_to_string(&p) {
            Ok(s) => serde_json::from_str(&s).unwrap_or_default(),
            Err(_) => Self::default(),
        }
    }

    pub fn save(&self) {
        let p = Self::path();
        if let Ok(s) = serde_json::to_string_pretty(self) {
            let _ = std::fs::write(&p, s);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ai_config_defaults_to_player() {
        let c = Config::default();
        assert_eq!(c.ai.mode, "player");
    }
}