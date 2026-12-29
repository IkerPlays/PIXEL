//! PIXEL Recovery: the versions autosave kept, ready to be restored.

use pixel_core::{AppInfo, Error, Result};
use pixel_project::history::{self, Version};
use pixel_project::Project;
use pixel_ui::{brand, widgets, PanelSpec, PixelApp, Shell};
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

pub const ICON: &[u8] = include_bytes!("../../../shared/icons/pixel-recovery.png");
pub const INFO: AppInfo = AppInfo {
    id: "pixel-recovery",
    name: "PIXEL Recovery",
    tagline: "Autosaved versions of your projects, ready to restore.",
    accent: [130, 200, 80],
};

/// Seconds between two looks at the history folder.
const REFRESH: f64 = 5.0;

/// What a row's button asks for.
enum Ask {
    Open(Version),
    Save(Version),
    Delete(Version),
}

pub struct App {
    root: PathBuf,
    /// Where versions opened from here are copied to.
    recovered: PathBuf,
    pub versions: Vec<Version>,
    looked: Option<f64>,
    /// Set by the Hub: restored files can be opened right away.
    pub can_open: bool,
    /// A restored file to open; the Hub takes it.
    pub send: Option<PathBuf>,
    /// The version a save dialog is open for.
    saving: Option<Version>,
    confirm: Option<PathBuf>,
    /// Text the project name has to contain.
    pub query: String,
    /// Only the versions of this application.
    pub app: Option<String>,
}

impl Default for App {
    fn default() -> Self {
        let config = pixel_platform::config_dir();
        Self::at(config.join("history"), config.join("recovered"))
    }
}

impl App {
    pub fn at(root: PathBuf, recovered: PathBuf) -> Self {
        Self {
            root,
            recovered,
            versions: Vec::new(),
            looked: None,
            can_open: false,
            send: None,
            saving: None,
            confirm: None,
            query: String::new(),
            app: None,
        }
    }

    pub fn refresh(&mut self) {
        self.versions = history::list(&self.root);
    }

    /// The versions that pass the search and the application filter.
    pub fn shown(&self) -> Vec<Version> {
        let query = self.query.trim().to_lowercase();
        self.versions
            .iter()
            .filter(|v| self.app.as_ref().is_none_or(|app| *app == v.app_id))
            .filter(|v| v.name.to_lowercase().contains(&query))
            .cloned()
            .collect()
    }

    /// Search box and application filter.
    fn filters(&mut self, ui: &mut egui::Ui, shell: &Shell) {
        let mut apps: Vec<String> = self.versions.iter().map(|v| v.app_id.clone()).collect();
        apps.sort();
        apps.dedup();
        // The last version of the chosen application may just have been deleted.
        if self.app.as_ref().is_some_and(|app| !apps.contains(app)) {
            self.app = None;
        }
        ui.horizontal_wrapped(|ui| {
            ui.add(
                egui::TextEdit::singleline(&mut self.query)
                    .hint_text(shell.t("Search"))
                    .desired_width(220.0),
            );
            let all = shell.t("All apps");
            let chosen = self.app.as_deref().map_or(all.to_string(), app_name);
            egui::ComboBox::from_id_salt("recovery-app")
                .selected_text(chosen)
                .show_ui(ui, |ui| {
                    ui.selectable_value(&mut self.app, None, all);
                    for app in &apps {
                        ui.selectable_value(&mut self.app, Some(app.clone()), app_name(app));
                    }
                });
        });
    }

    /// Writes a copy of `version` to `path`. The history keeps the original.
    pub fn save_copy(&self, version: &Version, path: &Path) -> Result<PathBuf> {
        let path = path.with_extension("pixel");
        Project::load(&version.path)
            .and_then(|project| project.save(&path))
            .map_err(|e| Error::msg(e.to_string()))?;
        Ok(path)
    }

    /// Copies `version` to a new file of its own, never over an existing one.
    pub fn restore(&self, version: &Version) -> Result<PathBuf> {
        std::fs::create_dir_all(&self.recovered)?;
        let mut path = self.recovered.join(format!("{}.pixel", version.name));
        let mut number = 2;
        while path.exists() {
            path = self
                .recovered
                .join(format!("{} {number}.pixel", version.name));
            number += 1;
        }
        self.save_copy(version, &path)
    }

    pub fn delete(&mut self, version: &Version) -> Result<()> {
        history::remove(version).map_err(|e| Error::msg(e.to_string()))?;
        self.refresh();
        Ok(())
    }

    fn row(&mut self, ui: &mut egui::Ui, shell: &Shell, version: &Version) -> Option<Ask> {
        let mut ask = None;
        widgets::card(ui).show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.horizontal_wrapped(|ui| {
                let icon = brand::icon(ui.ctx(), app_of(&version.app_id));
                ui.image((icon.id(), egui::vec2(32.0, 32.0)));
                ui.vertical(|ui| {
                    widgets::title(ui, &version.name);
                    ui.weak(format!(
                        "{} · {}",
                        age(version.saved_ms),
                        size(version.size)
                    ));
                });
                ui.add_space(12.0);
                if self.can_open && ui.button(shell.t("Restore")).clicked() {
                    ask = Some(Ask::Open(version.clone()));
                }
                if ui.button(shell.t("Export a copy…")).clicked() {
                    ask = Some(Ask::Save(version.clone()));
                }
                // Asks twice: there is no undo.
                if self.confirm.as_ref() == Some(&version.path) {
                    if ui.button(shell.t("Delete for good?")).clicked() {
                        ask = Some(Ask::Delete(version.clone()));
                    }
                } else if ui.button(shell.t("Delete")).clicked() {
                    self.confirm = Some(version.path.clone());
                }
            });
        });
        ask
    }
}

/// The application that made a version, for its icon.
fn app_of(id: &str) -> &'static str {
    [
        "pixel-draw",
        "pixel-video",
        "pixel-motion",
        "pixel-3d",
        "pixel-audio",
        "pixel-vector",
        "pixel-live",
        "pixel-recorder",
        "pixel-engine",
        "pixel-cad",
        "pixel-texture",
        "pixel-mockup",
        "pixel-code",
        "pixel-comic",
        "pixel-publisher",
        "pixel-font",
        "pixel-slides",
        "pixel-subtitles",
        "pixel-photo",
        "pixel-qr",
        "pixel-notes",
    ]
    .into_iter()
    .find(|known| *known == id)
    .unwrap_or("pixel-hub")
}

/// "pixel-draw" reads as "PIXEL Draw".
fn app_name(id: &str) -> String {
    match id.strip_prefix("pixel-").unwrap_or(id) {
        "3d" => "PIXEL 3D".into(),
        "cad" => "PIXEL CAD".into(),
        "qr" => "PIXEL QR".into(),
        "mockup" => "PIXEL UI".into(),
        rest => {
            let mut letters = rest.chars();
            let first = letters.next().map(|c| c.to_ascii_uppercase());
            format!("PIXEL {}{}", first.unwrap_or(' '), letters.as_str())
        }
    }
}

/// How long ago, in units that read the same in every language.
fn age(saved_ms: u64) -> String {
    let now = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_millis() as u64);
    let minutes = now.saturating_sub(saved_ms) / 60_000;
    match minutes {
        0 => "< 1 min".into(),
        1..=59 => format!("{minutes} min"),
        60..=1439 => format!("{} h", minutes / 60),
        _ => format!("{} d", minutes / 1440),
    }
}

fn size(bytes: u64) -> String {
    if bytes < 1 << 20 {
        format!("{} KB", bytes.div_ceil(1024))
    } else {
        format!("{:.1} MB", bytes as f64 / f64::from(1 << 20))
    }
}

impl PixelApp for App {
    fn info(&self) -> AppInfo {
        INFO
    }

    fn panels(&self) -> Vec<PanelSpec> {
        Vec::new()
    }

    fn panel(&mut self, _id: &str, _ui: &mut egui::Ui, _shell: &mut Shell) {}

    fn has_toolbar(&self) -> bool {
        false
    }

    fn workspace(&mut self, ui: &mut egui::Ui, shell: &mut Shell) {
        let now = ui.input(|i| i.time);
        if self.looked.is_none_or(|t| now - t >= REFRESH) {
            self.looked = Some(now);
            self.refresh();
        }
        if self.versions.is_empty() {
            ui.vertical_centered(|ui| {
                ui.add_space(ui.available_height() * 0.3);
                ui.heading(shell.t("Nothing to recover yet"));
                ui.weak(shell.t("Open work is kept here automatically every minute."));
            });
            return;
        }
        let mut ask = None;
        // Only the visible rows are laid out, however long the history gets.
        let height = 66.0;
        egui::Frame::new()
            .inner_margin(egui::Margin::symmetric(24, 16))
            .show(ui, |ui| {
                self.filters(ui, shell);
                ui.add_space(8.0);
                let versions = self.shown();
                if versions.is_empty() {
                    ui.weak(shell.t("Nothing matches"));
                }
                egui::ScrollArea::vertical()
                    .auto_shrink([false, false])
                    .show_rows(ui, height, versions.len(), |ui, rows| {
                        for version in &versions[rows] {
                            ask = self.row(ui, shell, version).or(ask.take());
                        }
                    });
            });
        match ask {
            Some(Ask::Open(version)) => match self.restore(&version) {
                Ok(path) => self.send = Some(path),
                Err(e) => shell.error(e),
            },
            Some(Ask::Save(version)) => {
                let name = format!("{}.pixel", version.name);
                self.saving = Some(version);
                shell.save("recover", "Export a copy…", &name, &["pixel"]);
            }
            Some(Ask::Delete(version)) => {
                let result = self.delete(&version);
                if let Err(e) = result {
                    shell.error(e);
                }
            }
            None => {}
        }
    }

    fn status(&self) -> String {
        let total: u64 = self.versions.iter().map(|v| v.size).sum();
        let count = self.versions.len();
        format!("{count} · {} · {}", size(total), self.root.display())
    }

    fn file_chosen(&mut self, tag: &str, path: PathBuf, shell: &mut Shell) {
        if tag == "recover" {
            if let Some(version) = self.saving.take() {
                let result = self.save_copy(&version, &path).map(|_| ());
                shell.report(result, "Copy exported");
            }
        }
    }

    fn file_dropped(&mut self, _path: PathBuf, _shell: &mut Shell) {}
}

#[cfg(all(target_os = "android", feature = "android-entry"))]
#[no_mangle]
fn android_main(app: pixel_ui::AndroidApp) {
    pixel_ui::run_android(app, App::default, ICON);
}
