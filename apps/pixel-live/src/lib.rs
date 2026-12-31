//! PIXEL Live: stream your screen or camera to an RTMP server.

use pixel_core::{AppInfo, Error, Result};
use pixel_media::capture::{stream_url, Output, System};
use pixel_media::{kind_of, MediaKind, IMAGE_EXTENSIONS};
use pixel_project::Project;
use pixel_recorder::{clock, load_scenes, scenes_project, Monitor, Scenes};
use pixel_ui::{widgets, Dock, PanelSpec, PixelApp, Shell};
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

pub const ICON: &[u8] = include_bytes!("../../../shared/icons/pixel-live.png");
pub const INFO: AppInfo = AppInfo {
    id: "pixel-live",
    name: "PIXEL Live",
    tagline: "Stream to your channel.",
    accent: [160, 80, 230],
};

/// What a project stores. The stream key is deliberately not part of it.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Setup {
    pub server: String,
    pub scenes: Scenes,
}

#[derive(Default)]
pub struct App {
    pub setup: Setup,
    saved: Setup,
    /// Kept in memory only.
    pub key: String,
    pub monitor: Monitor,
    project_path: Option<PathBuf>,
}

impl App {
    pub fn unsaved(&self) -> bool {
        self.setup != self.saved
    }

    pub fn go_live(&mut self) -> Result<()> {
        if self.monitor.session.is_some() {
            return Ok(());
        }
        let url = stream_url(&self.setup.server, &self.key)?;
        self.monitor
            .start(self.setup.scenes.current(), &Output::Stream(url))
    }

    pub fn save_project(&mut self, path: &Path) -> Result<()> {
        let path = path.with_extension("pixel");
        let name = path.file_stem().unwrap_or_default().to_string_lossy();
        let project = scenes_project(INFO.id, &name, &self.setup)?;
        project.save(&path).map_err(|e| Error::msg(e.to_string()))?;
        self.project_path = Some(path);
        self.saved = self.setup.clone();
        Ok(())
    }

    pub fn open_project(&mut self, path: &Path) -> Result<()> {
        let setup: Setup = load_scenes(path)?;
        if !setup.scenes.valid() {
            return Err(Error::msg("the project has no scenes"));
        }
        self.saved = setup.clone();
        self.setup = setup;
        self.project_path = Some(path.to_path_buf());
        Ok(())
    }

    fn save(&mut self, shell: &mut Shell, ask: bool) {
        match self.project_path.clone() {
            Some(path) if !ask => {
                let result = self.save_project(&path);
                shell.report(result, "Project saved");
            }
            _ => shell.save("save", "Save project…", "live.pixel", &["pixel"]),
        }
    }

    fn controls(&mut self, ui: &mut egui::Ui, shell: &mut Shell) {
        if System::current().is_none() {
            ui.colored_label(
                ui.visuals().warn_fg_color,
                shell.t("Screen capture is not available on this system."),
            );
            return;
        }
        if let Some(session) = &mut self.monitor.session {
            let stopping = session.stopping();
            if widgets::primary_button(ui, &shell.t("End stream")).clicked() && !stopping {
                session.stop();
            }
            return;
        }
        ui.label(shell.t("Server"));
        ui.add(
            egui::TextEdit::singleline(&mut self.setup.server)
                .hint_text("rtmp://…")
                .desired_width(f32::INFINITY),
        );
        ui.label(shell.t("Stream key"));
        ui.add(
            egui::TextEdit::singleline(&mut self.key)
                .password(true)
                .desired_width(f32::INFINITY),
        );
        ui.weak(shell.t("The key is not saved."));
        if widgets::primary_button(ui, &shell.t("Go live")).clicked() {
            if let Err(e) = self.go_live() {
                shell.error(e);
            }
        }
        if ui.button(shell.t("Preview")).clicked() {
            let ctx = ui.ctx().clone();
            let settings = self.setup.scenes.current().clone();
            if let Err(e) = self.monitor.take_preview(&ctx, &settings) {
                shell.error(e);
            }
        }
        ui.separator();
        self.setup.scenes.quality_ui(ui, shell);
    }
}

impl PixelApp for App {
    fn info(&self) -> AppInfo {
        INFO
    }

    fn panels(&self) -> Vec<PanelSpec> {
        if pixel_ui::phone::capture_supported() {
            return Vec::new();
        }
        vec![
            PanelSpec {
                id: "scenes",
                title: "Scenes",
                dock: Dock::Left,
                size: 240.0,
            },
            PanelSpec {
                id: "stream",
                title: "Stream",
                dock: Dock::Right,
                size: 240.0,
            },
        ]
    }

    fn panel(&mut self, id: &str, ui: &mut egui::Ui, shell: &mut Shell) {
        if id == "stream" {
            return self.controls(ui, shell);
        }
        let free = self.monitor.session.is_none();
        ui.add_enabled_ui(free, |ui| {
            if self.setup.scenes.ui(ui, shell) {
                shell.open("overlay", "Choose picture…", IMAGE_EXTENSIONS);
            }
        });
    }

    fn has_toolbar(&self) -> bool {
        false
    }

    fn workspace(&mut self, ui: &mut egui::Ui, shell: &mut Shell) {
        if pixel_ui::phone::capture_supported() {
            let target = Some((&mut self.setup.server, &mut self.key));
            let settings = self.setup.scenes.current_mut();
            return pixel_recorder::phone::page(ui, shell, settings, target);
        }
        self.monitor.ui(ui, shell);
    }

    fn menus(&mut self, ui: &mut egui::Ui, shell: &mut Shell) {
        ui.menu_button(shell.t("File"), |ui| {
            if ui.button(shell.t("Open project…")).clicked() {
                shell.open("open", "Open project…", &["pixel"]);
                ui.close();
            }
            if ui.button(shell.t("Save project…")).clicked() {
                self.save(shell, true);
                ui.close();
            }
        });
    }

    fn status(&self) -> String {
        match &self.monitor.session {
            Some(s) => format!("● {}", clock(s.stats().seconds)),
            None => String::new(),
        }
    }

    fn update(&mut self, ctx: &egui::Context, shell: &mut Shell) {
        if let Some(result) = self.monitor.poll(ctx) {
            shell.report(result, "Stream ended");
        }
        if shell.shortcut(ctx, "file.save", "Ctrl+S") {
            self.save(shell, false);
        }
    }

    fn snapshots(&mut self) -> Vec<Project> {
        if !self.unsaved() {
            return Vec::new();
        }
        let name = self.project_path.as_ref().and_then(|p| p.file_stem());
        let name = name.map_or("untitled".into(), |n| n.to_string_lossy());
        scenes_project(INFO.id, &name, &self.setup)
            .into_iter()
            .collect()
    }

    fn file_chosen(&mut self, tag: &str, path: PathBuf, shell: &mut Shell) {
        match tag {
            "open" => {
                if let Err(e) = self.open_project(&path) {
                    shell.error(e);
                }
            }
            "save" => {
                let result = self.save_project(&path);
                shell.report(result, "Project saved");
            }
            "overlay" => {
                self.setup.scenes.current_mut().overlay = path.to_string_lossy().into_owned();
            }
            _ => {}
        }
    }

    fn file_dropped(&mut self, path: PathBuf, shell: &mut Shell) {
        match kind_of(&path) {
            MediaKind::Project => self.file_chosen("open", path, shell),
            MediaKind::Image => self.file_chosen("overlay", path, shell),
            _ => shell.error(format!("Unsupported file: {}", path.display())),
        }
    }
}

#[cfg(all(target_os = "android", feature = "android-entry"))]
#[no_mangle]
fn android_main(app: pixel_ui::AndroidApp) {
    pixel_ui::run_android(app, App::default, ICON);
}
