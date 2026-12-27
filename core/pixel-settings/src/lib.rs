//! Preferences shared by all applications, stored as JSON.

use pixel_core::{write_atomic, Result};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ThemeChoice {
    #[default]
    Dark,
    Light,
    /// `theme.json` in the PIXEL configuration directory.
    Custom,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    pub theme: ThemeChoice,
    pub language: String,
    pub ui_scale: f32,
    /// Overrides of keyboard shortcuts: action id to text such as `Ctrl+Shift+Z`.
    pub shortcuts: BTreeMap<String, String>,
    /// Per-application free-form workspace settings.
    pub workspace: BTreeMap<String, serde_json::Value>,
    /// Keys written by newer versions are preserved.
    #[serde(flatten)]
    pub extra: BTreeMap<String, serde_json::Value>,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            theme: ThemeChoice::Dark,
            language: "en".into(),
            ui_scale: 1.0,
            shortcuts: BTreeMap::new(),
            workspace: BTreeMap::new(),
            extra: BTreeMap::new(),
        }
    }
}

impl Settings {
    pub fn file_in(dir: &Path) -> PathBuf {
        dir.join("settings.json")
    }

    /// Loads settings. A damaged file is backed up (never silently lost) and defaults are used.
    pub fn load(path: &Path) -> Self {
        let Ok(text) = std::fs::read_to_string(path) else {
            return Self::default();
        };
        match serde_json::from_str(&text) {
            Ok(settings) => settings,
            Err(_) => {
                let _ = std::fs::copy(path, path.with_extension("json.bak"));
                Self::default()
            }
        }
    }

    pub fn save(&self, path: &Path) -> Result<()> {
        let json = serde_json::to_vec_pretty(self).map_err(std::io::Error::from)?;
        write_atomic(path, &json)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keeps_unknown_keys_and_backs_up_damage() {
        let dir = std::env::temp_dir().join(format!("pixel-settings-{}", std::process::id()));
        let path = Settings::file_in(&dir);
        write_atomic(&path, br#"{"theme":"light","future_key":5}"#).unwrap();
        let loaded = Settings::load(&path);
        assert_eq!(loaded.theme, ThemeChoice::Light);
        loaded.save(&path).unwrap();
        assert!(std::fs::read_to_string(&path)
            .unwrap()
            .contains("future_key"));

        std::fs::write(&path, "not json").unwrap();
        assert_eq!(Settings::load(&path), Settings::default());
        assert!(path.with_extension("json.bak").exists());
        std::fs::remove_dir_all(dir).unwrap();
    }
}
