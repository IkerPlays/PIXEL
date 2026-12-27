use crate::{Limits, Manifest, Plugin};
use pixel_core::{Error, Result};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

#[derive(Debug, Clone)]
pub struct Discovered {
    pub manifest: Manifest,
    pub dir: PathBuf,
}

/// Plugins found on disk and the ones currently loaded.
#[derive(Default)]
pub struct Registry {
    found: BTreeMap<String, Discovered>,
    loaded: BTreeMap<String, Plugin>,
    /// Human readable reasons for plugins that were skipped.
    pub problems: Vec<String>,
}

impl Registry {
    /// Scans `root/*/plugin.toml`. The first plugin seen with an id wins.
    pub fn discover(&mut self, root: &Path) {
        let Ok(entries) = std::fs::read_dir(root) else {
            return;
        };
        let mut dirs: Vec<PathBuf> = entries.flatten().map(|e| e.path()).collect();
        dirs.sort();
        for dir in dirs {
            let file = dir.join("plugin.toml");
            if !file.is_file() {
                continue;
            }
            let parsed = std::fs::read_to_string(&file)
                .map_err(Error::from)
                .and_then(|t| Manifest::parse(&t));
            match parsed {
                Ok(m) if !m.compatible() => self.problems.push(format!(
                    "{}: needs plugin API {}, this build has {}",
                    m.id,
                    m.api,
                    crate::API_VERSION
                )),
                Ok(manifest) => {
                    self.found
                        .entry(manifest.id.clone())
                        .or_insert(Discovered { manifest, dir });
                }
                Err(e) => self.problems.push(format!("{}: {e}", file.display())),
            }
        }
    }

    pub fn for_app<'a>(&'a self, app_id: &'a str) -> impl Iterator<Item = &'a Discovered> {
        self.found
            .values()
            .filter(move |d| d.manifest.apps.iter().any(|a| a == app_id))
    }

    /// Load order with dependencies first; fails on missing, incompatible or cyclic ones.
    pub fn resolve(&self, id: &str) -> Result<Vec<String>> {
        fn visit(
            reg: &Registry,
            id: &str,
            path: &mut Vec<String>,
            order: &mut Vec<String>,
        ) -> Result<()> {
            if order.iter().any(|o| o == id) {
                return Ok(());
            }
            if path.iter().any(|p| p == id) {
                return Err(Error::msg(format!("dependency cycle at {id}")));
            }
            let plugin = reg
                .found
                .get(id)
                .ok_or_else(|| Error::msg(format!("missing plugin {id}")))?;
            path.push(id.to_owned());
            for (dep, req) in &plugin.manifest.dependencies {
                if let Some(d) = reg.found.get(dep) {
                    if !req.matches(&d.manifest.version) {
                        return Err(Error::msg(format!(
                            "{id} needs {dep} {req}, found {}",
                            d.manifest.version
                        )));
                    }
                }
                visit(reg, dep, path, order)?;
            }
            path.pop();
            order.push(id.to_owned());
            Ok(())
        }
        let mut order = Vec::new();
        visit(self, id, &mut Vec::new(), &mut order)?;
        Ok(order)
    }

    pub fn load(&mut self, id: &str) -> Result<&mut Plugin> {
        for step in self.resolve(id)? {
            if !self.loaded.contains_key(&step) {
                let d = &self.found[&step];
                let code = std::fs::read(d.dir.join(&d.manifest.entry))?;
                let plugin = Plugin::load(d.manifest.clone(), &code, Limits::default())?;
                self.loaded.insert(step, plugin);
            }
        }
        self.loaded
            .get_mut(id)
            .ok_or_else(|| Error::msg("plugin not loaded"))
    }

    /// Unloads a plugin unless another loaded plugin depends on it.
    pub fn unload(&mut self, id: &str) -> Result<()> {
        if let Some(user) = self
            .loaded
            .values()
            .find(|p| p.manifest.dependencies.contains_key(id))
        {
            return Err(Error::msg(format!("{} depends on {id}", user.manifest.id)));
        }
        self.loaded.remove(id);
        Ok(())
    }

    pub fn is_loaded(&self, id: &str) -> bool {
        self.loaded.contains_key(id)
    }
}
