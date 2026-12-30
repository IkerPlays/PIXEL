//! The asset library: an ordinary folder plus a small file with tags and favorites.

use pixel_core::{unique_path, write_atomic, Error, Result};
use pixel_media::{kind_of, MediaKind};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, HashSet};
use std::fs::File;
use std::io::{BufRead, BufReader};
use std::path::{Path, PathBuf};

const INDEX: &str = ".pixel-assets.json";

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Meta {
    #[serde(default)]
    pub favorite: bool,
    #[serde(default)]
    pub tags: Vec<String>,
}

#[derive(Debug, Clone)]
pub struct Item {
    pub path: PathBuf,
    pub name: String,
    pub folder: bool,
    pub kind: MediaKind,
    pub size: u64,
}

pub struct Library {
    pub root: PathBuf,
    meta: BTreeMap<String, Meta>,
}

fn valid_name(name: &str) -> Result<&str> {
    let name = name.trim();
    if name.is_empty() || name.starts_with('.') || name.contains(['/', '\\', ':']) {
        return Err(Error::msg(format!("\"{name}\" is not a valid name")));
    }
    Ok(name)
}

impl Library {
    pub fn open(root: PathBuf) -> Self {
        let meta = std::fs::read(root.join(INDEX))
            .ok()
            .and_then(|bytes| serde_json::from_slice(&bytes).ok())
            .unwrap_or_default();
        Self { root, meta }
    }

    /// Path relative to the library, with `/` on every system.
    fn key(&self, path: &Path) -> String {
        path.strip_prefix(&self.root)
            .unwrap_or(path)
            .components()
            .map(|c| c.as_os_str().to_string_lossy())
            .collect::<Vec<_>>()
            .join("/")
    }

    pub fn meta(&self, path: &Path) -> Meta {
        self.meta.get(&self.key(path)).cloned().unwrap_or_default()
    }

    fn save(&self) -> Result<()> {
        let bytes = serde_json::to_vec_pretty(&self.meta).map_err(|e| Error::msg(e.to_string()))?;
        std::fs::create_dir_all(&self.root)?;
        write_atomic(&self.root.join(INDEX), &bytes)
    }

    pub fn set_meta(&mut self, path: &Path, meta: Meta) -> Result<()> {
        let key = self.key(path);
        if meta == Meta::default() {
            self.meta.remove(&key);
        } else {
            self.meta.insert(key, meta);
        }
        self.save()
    }

    /// Entries of one folder, or of the whole library when `deep`. Folders come first.
    pub fn list(&self, folder: &Path, deep: bool) -> Vec<Item> {
        let mut items = Vec::new();
        let mut pending = vec![folder.to_path_buf()];
        while let Some(dir) = pending.pop() {
            for entry in std::fs::read_dir(dir).into_iter().flatten().flatten() {
                let path = entry.path();
                let name = entry.file_name().to_string_lossy().into_owned();
                // Symbolic links are not followed, so a loop cannot occur.
                let Ok(kind) = entry.file_type() else {
                    continue;
                };
                if name.starts_with('.') || kind.is_symlink() {
                    continue;
                }
                if deep && kind.is_dir() {
                    pending.push(path.clone());
                }
                items.push(Item {
                    kind: kind_of(&path),
                    folder: kind.is_dir(),
                    size: entry.metadata().map_or(0, |m| m.len()),
                    path,
                    name,
                });
            }
        }
        items.sort_by(|a, b| {
            b.folder
                .cmp(&a.folder)
                .then_with(|| a.name.to_lowercase().cmp(&b.name.to_lowercase()))
        });
        items
    }

    pub fn tags(&self) -> Vec<String> {
        let mut tags: Vec<String> = self.meta.values().flat_map(|m| m.tags.clone()).collect();
        tags.sort();
        tags.dedup();
        tags
    }

    /// Copies a file into a folder of the library without overwriting anything.
    pub fn import(&self, file: &Path, folder: &Path) -> Result<PathBuf> {
        let name = file
            .file_name()
            .ok_or_else(|| Error::msg("that is not a file"))?;
        std::fs::create_dir_all(folder)?;
        let target = unique_path(&folder.join(name));
        std::fs::copy(file, &target)?;
        Ok(target)
    }

    pub fn new_folder(&self, parent: &Path, name: &str) -> Result<PathBuf> {
        let path = parent.join(valid_name(name)?);
        std::fs::create_dir_all(parent)?;
        std::fs::create_dir(&path)?;
        Ok(path)
    }

    /// Moves the entries of `old` (and of anything inside it) to `new` in the index.
    fn rekey(&mut self, old: &str, new: Option<&str>) {
        let inside = format!("{old}/");
        let affected: Vec<String> = self
            .meta
            .keys()
            .filter(|k| *k == old || k.starts_with(&inside))
            .cloned()
            .collect();
        for key in affected {
            if let (Some(meta), Some(new)) = (self.meta.remove(&key), new) {
                self.meta
                    .insert(format!("{new}{}", &key[old.len()..]), meta);
            }
        }
    }

    pub fn rename(&mut self, path: &Path, name: &str) -> Result<PathBuf> {
        let target = path.with_file_name(valid_name(name)?);
        if target == path {
            return Ok(target);
        }
        if target.exists() {
            return Err(Error::msg(format!("\"{name}\" already exists")));
        }
        std::fs::rename(path, &target)?;
        let (old, new) = (self.key(path), self.key(&target));
        self.rekey(&old, Some(&new));
        self.save()?;
        Ok(target)
    }

    /// Deletes a file or folder of the library for good.
    pub fn delete(&mut self, path: &Path) -> Result<()> {
        if !path.starts_with(&self.root) || path == self.root {
            return Err(Error::msg("only items of the library can be deleted"));
        }
        if path.is_dir() {
            std::fs::remove_dir_all(path)?;
        } else {
            std::fs::remove_file(path)?;
        }
        let key = self.key(path);
        self.rekey(&key, None);
        self.save()
    }
}

/// The files among `items` whose content is also in another of them.
pub fn duplicates(items: &[Item]) -> HashSet<PathBuf> {
    let mut sizes: BTreeMap<u64, Vec<&Path>> = BTreeMap::new();
    for item in items.iter().filter(|i| !i.folder && i.size > 0) {
        sizes.entry(item.size).or_default().push(&item.path);
    }
    let mut found = HashSet::new();
    for paths in sizes.into_values().filter(|p| p.len() > 1) {
        // One file of each different content, against which the rest are compared.
        let mut firsts: Vec<&Path> = Vec::new();
        for path in paths {
            match firsts.iter().find(|first| same_content(first, path)) {
                Some(first) => {
                    found.insert(first.to_path_buf());
                    found.insert(path.to_path_buf());
                }
                None => firsts.push(path),
            }
        }
    }
    found
}

/// Compares two files piece by piece; a file that cannot be read matches nothing.
fn same_content(a: &Path, b: &Path) -> bool {
    let (Ok(a), Ok(b)) = (File::open(a), File::open(b)) else {
        return false;
    };
    let (mut a, mut b) = (BufReader::new(a), BufReader::new(b));
    loop {
        let (Ok(left), Ok(right)) = (a.fill_buf(), b.fill_buf()) else {
            return false;
        };
        let length = left.len().min(right.len());
        if length == 0 {
            return left.len() == right.len();
        }
        if left[..length] != right[..length] {
            return false;
        }
        a.consume(length);
        b.consume(length);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn organises_files_and_keeps_their_tags() {
        let dir = std::env::temp_dir().join(format!("pixel-library-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("src.png"), b"x").unwrap();
        let mut library = Library::open(dir.join("lib"));
        let root = library.root.clone();
        let folder = library.new_folder(&root, "art").unwrap();
        let first = library.import(&dir.join("src.png"), &folder).unwrap();
        let second = library.import(&dir.join("src.png"), &folder).unwrap();
        assert_ne!(first, second);
        let meta = Meta {
            favorite: true,
            tags: vec!["hero".into()],
        };
        library.set_meta(&first, meta.clone()).unwrap();
        let renamed = library.rename(&folder, "sprites").unwrap();
        let moved = renamed.join("src.png");
        assert_eq!(Library::open(root.clone()).meta(&moved), meta);
        assert_eq!(library.list(&root, true).len(), 3);
        assert!(library.rename(&moved, "../escape").is_err());
        assert!(library.delete(&dir.join("src.png")).is_err());
        library.delete(&renamed).unwrap();
        assert!(library.list(&root, true).is_empty() && library.tags().is_empty());
        std::fs::remove_dir_all(dir).unwrap();
    }
}
