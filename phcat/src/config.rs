//! Persistent configuration (appearance for now).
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

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct Config {
    pub appearance: Appearance,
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