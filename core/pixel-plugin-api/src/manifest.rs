use pixel_core::{Error, Result};
use serde::Deserialize;
use std::collections::BTreeMap;

/// Version of the host interface implemented by this build.
pub const API_VERSION: &str = "1.0.0";

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
pub enum Permission {
    /// Read and modify the pixels of the image the user applies the plugin to.
    #[serde(rename = "image")]
    Image,
}

#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Manifest {
    pub id: String,
    pub name: String,
    pub version: semver::Version,
    /// Requirement on the host API, e.g. `^1.0`.
    pub api: semver::VersionReq,
    #[serde(default)]
    pub description: String,
    /// `.wasm` or `.wat` file next to the manifest.
    pub entry: String,
    /// Application ids that may load the plugin.
    pub apps: Vec<String>,
    #[serde(default)]
    pub permissions: Vec<Permission>,
    /// Other plugins required, id to version requirement.
    #[serde(default)]
    pub dependencies: BTreeMap<String, semver::VersionReq>,
}

impl Manifest {
    pub fn parse(text: &str) -> Result<Self> {
        let m: Manifest =
            toml::from_str(text).map_err(|e| Error::msg(format!("invalid plugin.toml: {e}")))?;
        let id_ok = !m.id.is_empty()
            && m.id
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || "-_.".contains(c));
        if !id_ok {
            return Err(Error::msg(
                "plugin id may only contain letters, digits, '-', '_', '.'",
            ));
        }
        if m.entry.contains(['/', '\\']) || m.entry.starts_with('.') {
            return Err(Error::msg(
                "plugin entry must be a file next to plugin.toml",
            ));
        }
        Ok(m)
    }

    pub fn compatible(&self) -> bool {
        self.api
            .matches(&semver::Version::parse(API_VERSION).expect("valid constant"))
    }
}
