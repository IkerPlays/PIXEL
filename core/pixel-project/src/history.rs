//! Earlier versions of projects, kept by autosave and listed by PIXEL Recovery.
//!
//! Laid out as `root/<application>/<project name>/<unix milliseconds>.pixel`.

use crate::{Project, ProjectError};
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

/// Versions kept of each project; older ones are removed.
pub const KEEP: usize = 15;

#[derive(Debug, Clone, PartialEq)]
pub struct Version {
    pub path: PathBuf,
    pub app_id: String,
    pub name: String,
    /// When it was kept, in milliseconds since 1970.
    pub saved_ms: u64,
    pub size: u64,
}

/// A name that is safe as a single folder on every system.
fn folder(name: &str) -> String {
    let safe: String = name
        .chars()
        .map(|c| match c {
            c if c.is_alphanumeric() || matches!(c, ' ' | '-' | '_') => c,
            _ => '_',
        })
        .take(64)
        .collect();
    match safe.trim() {
        "" => "untitled".into(),
        trimmed => trimmed.to_owned(),
    }
}

/// Stores a version of the project, unless the newest one already has the same
/// content. Returns the new file.
pub fn keep(root: &Path, project: &Project) -> Result<Option<PathBuf>, ProjectError> {
    let dir = root
        .join(folder(&project.manifest.app_id))
        .join(folder(&project.manifest.name));
    let mut versions = files(&dir);
    if let Some((_, newest)) = versions.last() {
        let same = Project::load(newest).is_ok_and(|old| {
            old.entries == project.entries && old.manifest.assets == project.manifest.assets
        });
        if same {
            return Ok(None);
        }
    }
    std::fs::create_dir_all(&dir)?;
    let now = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_millis() as u64);
    // Later than every version kept, even if the clock went backwards.
    let stamp = versions.last().map_or(now, |(last, _)| now.max(last + 1));
    let path = dir.join(format!("{stamp}.pixel"));
    project.save(&path)?;
    versions.push((stamp, path.clone()));
    for (_, old) in versions.iter().take(versions.len().saturating_sub(KEEP)) {
        std::fs::remove_file(old)?;
    }
    Ok(Some(path))
}

/// The versions in one project folder, oldest first.
fn files(dir: &Path) -> Vec<(u64, PathBuf)> {
    let mut found: Vec<(u64, PathBuf)> = std::fs::read_dir(dir)
        .into_iter()
        .flatten()
        .filter_map(|entry| {
            let path = entry.ok()?.path();
            let stamp = path.file_stem()?.to_str()?.parse().ok()?;
            (path.extension()? == "pixel").then_some((stamp, path))
        })
        .collect();
    found.sort();
    found
}

fn folders(dir: &Path) -> Vec<(String, PathBuf)> {
    std::fs::read_dir(dir)
        .into_iter()
        .flatten()
        .filter_map(|entry| {
            let path = entry.ok()?.path();
            let name = path.file_name()?.to_str()?.to_owned();
            path.is_dir().then_some((name, path))
        })
        .collect()
}

/// Every version of every project, the newest first.
pub fn list(root: &Path) -> Vec<Version> {
    let mut all = Vec::new();
    for (app_id, app_dir) in folders(root) {
        for (name, dir) in folders(&app_dir) {
            for (saved_ms, path) in files(&dir) {
                let size = std::fs::metadata(&path).map_or(0, |m| m.len());
                all.push(Version {
                    path,
                    app_id: app_id.clone(),
                    name: name.clone(),
                    saved_ms,
                    size,
                });
            }
        }
    }
    all.sort_by_key(|v| std::cmp::Reverse(v.saved_ms));
    all
}

/// Deletes one version, and its folder once it is empty.
pub fn remove(version: &Version) -> Result<(), ProjectError> {
    std::fs::remove_file(&version.path)?;
    if let Some(dir) = version.path.parent() {
        // Fails, rightly, while other versions remain.
        let _ = std::fs::remove_dir(dir);
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keeps_changes_only_and_prunes_the_oldest() {
        let root = std::env::temp_dir().join(format!("pixel-history-{}", std::process::id()));
        let mut project = Project::new("pixel-draw", "my/../art");
        for i in 0..KEEP + 3 {
            project.entries.insert("a".into(), vec![i as u8]);
            assert!(keep(&root, &project).unwrap().is_some());
            assert!(keep(&root, &project).unwrap().is_none());
        }
        let versions = list(&root);
        assert_eq!(versions.len(), KEEP);
        assert!(versions[0].saved_ms > versions[1].saved_ms);
        assert!(versions[0].path.starts_with(root.join("pixel-draw")));
        assert_eq!(Project::load(&versions[0].path).unwrap().entries["a"], [17]);
        remove(&versions[0]).unwrap();
        assert_eq!(list(&root).len(), KEEP - 1);
        std::fs::remove_dir_all(root).unwrap();
    }
}
