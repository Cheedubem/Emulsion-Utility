//! Settings file shared by the engine and the control panel.
//!
//! Location: %APPDATA%\Emulsion\config.json
//! The panel writes this file; the engine notices the change within a
//! second and rebuilds its overlays. Missing fields fall back to defaults,
//! so old files keep working as options are added.

use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::path::PathBuf;

#[derive(Serialize, Deserialize, Clone, PartialEq, Debug)]
#[serde(default)]
pub struct Grain {
    pub intensity: f32, // 0-100
    pub size: f32,      // 1.0-4.0
    pub softness: f32,  // 0-3
    pub contrast: f32,  // 20-200 (percent)
    pub balance: f32,   // -100..100, dark specks to light specks
    pub density: f32,   // 10-100 (percent of pixels with grain)
    pub chroma: f32,    // 0-100 (percent), colour amount in colour mode
    pub fps: u32,       // 6-60
    pub animated: bool,
    pub mono: bool,
}

impl Default for Grain {
    // Same defaults as the Chrome extension.
    fn default() -> Self {
        Grain { intensity: 35.0, size: 1.5, softness: 0.0, contrast: 100.0, balance: 0.0, density: 100.0, chroma: 100.0, fps: 18, animated: true, mono: true }
    }
}

#[derive(Serialize, Deserialize, Clone, PartialEq, Debug)]
#[serde(default)]
pub struct Monitor {
    pub enabled: bool,
    pub grain: Grain,
}

impl Default for Monitor {
    fn default() -> Self {
        Monitor { enabled: true, grain: Grain::default() }
    }
}

#[derive(Serialize, Deserialize, Clone, PartialEq, Debug)]
#[serde(default)]
pub struct Config {
    /// Master switch (also toggled by Alt+G, which does not save).
    pub enabled: bool,
    /// Keep the grain out of screenshots and screen recordings.
    pub exclude_from_capture: bool,
    /// Used for any monitor without its own entry.
    pub default_monitor: Monitor,
    /// Per-monitor overrides, keyed by Windows display name (e.g. "DISPLAY1").
    pub monitors: BTreeMap<String, Monitor>,
}

impl Default for Config {
    fn default() -> Self {
        Config {
            enabled: true,
            exclude_from_capture: false,
            default_monitor: Monitor::default(),
            monitors: BTreeMap::new(),
        }
    }
}

impl Config {
    pub fn path() -> PathBuf {
        let base = std::env::var_os("APPDATA").map(PathBuf::from).unwrap_or_else(|| PathBuf::from("."));
        base.join("Emulsion").join("config.json")
    }

    /// Loads the file, writing a default one on first run. A broken file
    /// falls back to defaults instead of crashing.
    pub fn load() -> Config {
        let path = Self::path();
        match std::fs::read_to_string(&path) {
            Ok(text) => serde_json::from_str(&text).unwrap_or_default(),
            Err(_) => {
                let cfg = Config::default();
                cfg.save();
                cfg
            }
        }
    }

    pub fn save(&self) {
        let path = Self::path();
        if let Some(dir) = path.parent() {
            let _ = std::fs::create_dir_all(dir);
        }
        if let Ok(text) = serde_json::to_string_pretty(self) {
            let _ = std::fs::write(path, text);
        }
    }

    pub fn monitor(&self, key: &str) -> &Monitor {
        self.monitors.get(key).unwrap_or(&self.default_monitor)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn partial_file_fills_defaults() {
        let c: Config = serde_json::from_str(r#"{"monitors":{"DISPLAY1":{"grain":{"intensity":50}}}}"#).unwrap();
        assert!(c.enabled);
        assert_eq!(c.monitor("DISPLAY1").grain.intensity, 50.0);
        assert_eq!(c.monitor("DISPLAY1").grain.size, 1.5);
        assert!(c.monitor("DISPLAY2").enabled);
        assert_eq!(c.monitor("DISPLAY1").grain.density, 100.0);
    }
}
