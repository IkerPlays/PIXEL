//! The `.pixel` project format: a ZIP container with a versioned `manifest.json`
//! plus any number of data entries. See `docs/architecture/project-format.md`.

pub mod history;

use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};
use std::collections::BTreeMap;
use std::io::{Cursor, Read, Write};
use std::path::Path;
use std::time::{SystemTime, UNIX_EPOCH};

/// Schema written by this version.
pub const SCHEMA_VERSION: u32 = 1;
const MANIFEST: &str = "manifest.json";
/// Upper bound for one decompressed entry, to reject decompression bombs.
const MAX_ENTRY: u64 = 1 << 30;

#[derive(Debug, thiserror::Error)]
pub enum ProjectError {
    #[error("I/O error: {0}")]
    Io(#[from] std::io::Error),
    #[error("not a PIXEL project: {0}")]
    Invalid(String),
    #[error("this project needs a newer PIXEL (schema {needed}, supported {SCHEMA_VERSION})")]
    TooNew { needed: u32 },
}

fn invalid(e: impl std::fmt::Display) -> ProjectError {
    ProjectError::Invalid(e.to_string())
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct AssetRef {
    pub name: String,
    /// Either an entry inside the container or a path to an external file.
    pub path: String,
    pub kind: String,
    #[serde(default)]
    pub external: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Manifest {
    pub schema_version: u32,
    /// Oldest schema able to read this file without losing meaning.
    pub min_reader_version: u32,
    pub app_id: String,
    pub app_version: String,
    pub name: String,
    pub created_unix: u64,
    pub modified_unix: u64,
    #[serde(default)]
    pub assets: Vec<AssetRef>,
    #[serde(default)]
    pub settings: Map<String, Value>,
    /// Fields added by newer versions are kept when saving again.
    #[serde(flatten)]
    pub extra: Map<String, Value>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Project {
    pub manifest: Manifest,
    pub entries: BTreeMap<String, Vec<u8>>,
}

fn now() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_secs())
}

/// A migration upgrades a manifest from schema `from` to `from + 1`.
pub struct Migration {
    pub from: u32,
    pub apply: fn(&mut Map<String, Value>),
}

/// Registry of schema migrations. Empty while only schema 1 exists.
pub const MIGRATIONS: &[Migration] = &[];

pub fn migrate(
    manifest: &mut Map<String, Value>,
    migrations: &[Migration],
    target: u32,
) -> Result<(), ProjectError> {
    let mut version = manifest
        .get("schema_version")
        .and_then(Value::as_u64)
        .ok_or_else(|| invalid("missing schema_version"))? as u32;
    while version < target {
        let step = migrations
            .iter()
            .find(|m| m.from == version)
            .ok_or_else(|| invalid(format!("no migration from schema {version}")))?;
        (step.apply)(manifest);
        version += 1;
        manifest.insert("schema_version".into(), version.into());
    }
    Ok(())
}

/// Entry names must stay inside the container.
fn safe_entry(name: &str) -> bool {
    !name.is_empty()
        && name != MANIFEST
        && !name.starts_with('/')
        && !name.contains('\\')
        && !name.contains(':')
        && name.split('/').all(|part| !part.is_empty() && part != "..")
}

impl Project {
    pub fn new(app_id: &str, name: &str) -> Self {
        let time = now();
        Self {
            manifest: Manifest {
                schema_version: SCHEMA_VERSION,
                min_reader_version: 1,
                app_id: app_id.into(),
                app_version: pixel_core::VERSION.into(),
                name: name.into(),
                created_unix: time,
                modified_unix: time,
                assets: Vec::new(),
                settings: Map::new(),
                extra: Map::new(),
            },
            entries: BTreeMap::new(),
        }
    }

    pub fn validate(&self) -> Result<(), ProjectError> {
        let m = &self.manifest;
        if m.app_id.is_empty() {
            return Err(invalid("empty app_id"));
        }
        if let Some(bad) = self.entries.keys().find(|n| !safe_entry(n)) {
            return Err(invalid(format!("unsafe entry name {bad:?}")));
        }
        if let Some(missing) = m
            .assets
            .iter()
            .find(|a| !a.external && !self.entries.contains_key(&a.path))
        {
            return Err(invalid(format!("missing asset entry {:?}", missing.path)));
        }
        Ok(())
    }

    pub fn to_bytes(&self) -> Result<Vec<u8>, ProjectError> {
        self.validate()?;
        let mut zip = zip::ZipWriter::new(Cursor::new(Vec::new()));
        let options = zip::write::SimpleFileOptions::default()
            .compression_method(zip::CompressionMethod::Deflated);
        zip.start_file(MANIFEST, options).map_err(invalid)?;
        let mut manifest = self.manifest.clone();
        manifest.modified_unix = now();
        zip.write_all(&serde_json::to_vec_pretty(&manifest).map_err(invalid)?)?;
        for (name, data) in &self.entries {
            zip.start_file(name.as_str(), options).map_err(invalid)?;
            zip.write_all(data)?;
        }
        Ok(zip.finish().map_err(invalid)?.into_inner())
    }

    pub fn from_bytes(bytes: &[u8]) -> Result<Self, ProjectError> {
        let mut zip = zip::ZipArchive::new(Cursor::new(bytes)).map_err(invalid)?;
        let mut manifest_bytes = None;
        let mut entries = BTreeMap::new();
        for index in 0..zip.len() {
            let file = zip.by_index(index).map_err(invalid)?;
            if file.is_dir() {
                continue;
            }
            let name = file.name().map_err(invalid)?.into_owned();
            let mut data = Vec::new();
            file.take(MAX_ENTRY + 1).read_to_end(&mut data)?;
            if data.len() as u64 > MAX_ENTRY {
                return Err(invalid("entry too large"));
            }
            if name == MANIFEST {
                manifest_bytes = Some(data);
            } else {
                entries.insert(name, data);
            }
        }
        let bytes = manifest_bytes.ok_or_else(|| invalid("missing manifest.json"))?;
        let mut raw: Map<String, Value> = serde_json::from_slice(&bytes).map_err(invalid)?;
        let needed = raw
            .get("min_reader_version")
            .and_then(Value::as_u64)
            .unwrap_or(1) as u32;
        if needed > SCHEMA_VERSION {
            return Err(ProjectError::TooNew { needed });
        }
        migrate(&mut raw, MIGRATIONS, SCHEMA_VERSION)?;
        let manifest: Manifest = serde_json::from_value(Value::Object(raw)).map_err(invalid)?;
        let project = Self { manifest, entries };
        project.validate()?;
        Ok(project)
    }

    pub fn save(&self, path: &Path) -> Result<(), ProjectError> {
        let bytes = self.to_bytes()?;
        pixel_core::write_atomic(path, &bytes)
            .map_err(|e| ProjectError::Io(std::io::Error::other(e.to_string())))
    }

    pub fn load(path: &Path) -> Result<Self, ProjectError> {
        Self::from_bytes(&std::fs::read(path)?)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn round_trip_preserves_unknown_fields() {
        let mut p = Project::new("pixel-draw", "demo");
        p.manifest.extra.insert("future".into(), 7.into());
        p.entries.insert("layers/0.png".into(), vec![1, 2, 3]);
        let back = Project::from_bytes(&p.to_bytes().unwrap()).unwrap();
        assert_eq!(back.entries, p.entries);
        assert_eq!(back.manifest.extra["future"], 7);
    }

    #[test]
    fn refuses_newer_and_unsafe_projects() {
        let mut p = Project::new("pixel-draw", "demo");
        p.manifest.min_reader_version = SCHEMA_VERSION + 1;
        assert!(matches!(
            Project::from_bytes(&p.to_bytes().unwrap()),
            Err(ProjectError::TooNew { .. })
        ));
        let mut p = Project::new("pixel-draw", "demo");
        p.entries.insert("../escape".into(), vec![]);
        assert!(p.to_bytes().is_err());
        assert!(Project::from_bytes(b"garbage").is_err());
    }

    #[test]
    fn migrations_run_in_order() {
        let steps = [Migration {
            from: 1,
            apply: |m| {
                m.insert("renamed".into(), true.into());
            },
        }];
        let mut raw = Map::new();
        raw.insert("schema_version".into(), 1.into());
        migrate(&mut raw, &steps, 2).unwrap();
        assert_eq!(raw["schema_version"], 2);
        assert_eq!(raw["renamed"], true);
        assert!(migrate(&mut raw, &steps, 3).is_err());
    }
}
