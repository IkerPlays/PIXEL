//! PIXEL Photo: a small photo library with non-destructive development.

pub mod develop;

use develop::{Crop, Settings};
use pixel_core::{AppInfo, Error, Result};
use pixel_media::{kind_of, MediaKind, IMAGE_EXTENSIONS};
use pixel_project::{AssetRef, Project};
use pixel_renderer::Raster;
use pixel_ui::jobs::Job;
use pixel_ui::{widgets, Dock, PanelSpec, PixelApp, Shell};
use serde::{Deserialize, Serialize};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::Arc;

pub const ICON: &[u8] = include_bytes!("../../../shared/icons/pixel-photo.png");
pub const INFO: AppInfo = AppInfo {
    id: "pixel-photo",
    name: "PIXEL Photo",
    tagline: "Develop photos without ever touching the originals.",
    accent: [70, 200, 160],
};

const ENTRY: &str = "photos.json";
/// Longest edge of the picture edited on screen.
const PREVIEW: usize = 1280;
const UNDO: usize = 200;

#[derive(Debug, Clone, PartialEq)]
pub struct Photo {
    pub name: String,
    /// The original file, never changed.
    pub original: Arc<[u8]>,
    pub settings: Settings,
}

#[derive(Serialize, Deserialize)]
struct Stored {
    name: String,
    entry: String,
    settings: Settings,
}

/// What the screen shows, and what it was made from.
struct View {
    photo: usize,
    settings: Settings,
    texture: egui::TextureHandle,
    histogram: [f32; 64],
}

#[derive(Default)]
pub struct App {
    pub photos: Vec<Photo>,
    pub current: usize,
    saved: Vec<Photo>,
    project_path: Option<PathBuf>,
    /// The shrunk original of the current photo.
    source: Option<(usize, Raster)>,
    view: Option<View>,
    undo: Vec<(usize, Settings)>,
    /// Settings as they were when the last change was committed.
    committed: Option<(usize, Settings)>,
    copied: Option<Settings>,
    before: bool,
    /// The ZIP of every photo being written in the background.
    exporting: Option<Job<Result<PathBuf>>>,
}

fn percent(v: f32) -> String {
    format!("{:+.0}", v * 100.0)
}

impl App {
    pub fn unsaved(&self) -> bool {
        self.photos != self.saved
    }

    pub fn settings(&mut self) -> Option<&mut Settings> {
        self.photos.get_mut(self.current).map(|p| &mut p.settings)
    }

    pub fn select(&mut self, index: usize) {
        self.commit();
        self.current = index.min(self.photos.len().saturating_sub(1));
        self.committed = None;
        self.commit();
    }

    /// Adds a picture file to the library.
    pub fn import(&mut self, path: &Path) -> Result<()> {
        if std::fs::metadata(path)?.len() > 256 << 20 {
            return Err(Error::msg("the picture is too large"));
        }
        let original: Arc<[u8]> = std::fs::read(path)?.into();
        // Refuse now what could not be shown later.
        pixel_media::images::decode(&original)?;
        let name = path.file_name().unwrap_or_default().to_string_lossy();
        self.photos.push(Photo {
            name: name.into_owned(),
            original,
            settings: Settings::default(),
        });
        self.select(self.photos.len() - 1);
        Ok(())
    }

    pub fn remove(&mut self) {
        if self.current >= self.photos.len() {
            return;
        }
        self.photos.remove(self.current);
        // Positions shift, so the old steps would land on other photos.
        self.undo.clear();
        self.source = None;
        self.view = None;
        self.committed = None;
        self.select(self.current);
    }

    /// Records the change made since the last call as one undo step.
    pub fn commit(&mut self) {
        let Some(photo) = self.photos.get(self.current) else {
            return;
        };
        let now = (self.current, photo.settings);
        match self.committed {
            Some(old) if old.0 == now.0 && old.1 != now.1 => {
                self.undo.push(old);
                if self.undo.len() > UNDO {
                    self.undo.remove(0);
                }
            }
            _ => {}
        }
        self.committed = Some(now);
    }

    pub fn undo(&mut self) {
        self.commit();
        if let Some((index, settings)) = self.undo.pop() {
            if let Some(photo) = self.photos.get_mut(index) {
                photo.settings = settings;
                self.current = index;
                self.committed = Some((index, settings));
            }
        }
    }

    /// The current photo developed at full size.
    pub fn develop(&self) -> Result<Raster> {
        let photo = self
            .photos
            .get(self.current)
            .ok_or_else(|| Error::msg("there is no photo"))?;
        let source = pixel_media::images::decode(&photo.original)?;
        Ok(photo.settings.apply(&source))
    }

    /// Develops every photo and writes them as JPEGs into one ZIP, without
    /// blocking the window.
    pub fn export_all(&self, path: &Path) -> Job<Result<PathBuf>> {
        let photos = self.photos.clone();
        let path = path.with_extension("zip");
        Job::spawn(move || {
            let fail = |e: zip::result::ZipError| Error::msg(e.to_string());
            let mut zip = zip::ZipWriter::new(std::io::Cursor::new(Vec::new()));
            // JPEG is already compressed.
            let options = zip::write::SimpleFileOptions::default()
                .compression_method(zip::CompressionMethod::Stored);
            for (i, photo) in photos.iter().enumerate() {
                let source = pixel_media::images::decode(&photo.original)?;
                let image = photo.settings.apply(&source);
                let stem = Path::new(&photo.name).file_stem().unwrap_or_default();
                // The number keeps two files of the same name apart.
                let name = format!("{:03}-{}.jpg", i + 1, stem.to_string_lossy());
                zip.start_file(name, options).map_err(fail)?;
                zip.write_all(&pixel_media::images::encode_jpeg(&image, 92)?)?;
            }
            let bytes = zip.finish().map_err(fail)?.into_inner();
            pixel_core::write_atomic(&path, &bytes)?;
            Ok(path)
        })
    }

    /// What saving under `name` would write.
    fn project(&self, name: &str) -> Result<Project> {
        let mut project = Project::new(INFO.id, name);
        let mut list = Vec::new();
        for (i, photo) in self.photos.iter().enumerate() {
            let extension = photo.name.rsplit_once('.').map_or("img", |(_, e)| e);
            let entry = format!("photos/{i}.{}", extension.to_ascii_lowercase());
            project
                .entries
                .insert(entry.clone(), photo.original.to_vec());
            project.manifest.assets.push(AssetRef {
                name: photo.name.clone(),
                path: entry.clone(),
                kind: "photo".into(),
                external: false,
            });
            list.push(Stored {
                name: photo.name.clone(),
                entry,
                settings: photo.settings,
            });
        }
        let json = serde_json::to_vec_pretty(&list).map_err(|e| Error::msg(e.to_string()))?;
        project.entries.insert(ENTRY.into(), json);
        Ok(project)
    }

    pub fn save_project(&mut self, path: &Path) -> Result<()> {
        let path = path.with_extension("pixel");
        let name = path.file_stem().unwrap_or_default().to_string_lossy();
        let project = self.project(&name)?;
        project.save(&path).map_err(|e| Error::msg(e.to_string()))?;
        self.project_path = Some(path);
        self.saved = self.photos.clone();
        Ok(())
    }

    pub fn open_project(&mut self, path: &Path) -> Result<()> {
        let project = Project::load(path).map_err(|e| Error::msg(e.to_string()))?;
        let bytes = project
            .entries
            .get(ENTRY)
            .ok_or_else(|| Error::msg("the project has no photos"))?;
        let list: Vec<Stored> = serde_json::from_slice(bytes)
            .map_err(|e| Error::msg(format!("invalid photo list: {e}")))?;
        let photos = list
            .into_iter()
            .map(|s| {
                let data = project
                    .entries
                    .get(&s.entry)
                    .ok_or_else(|| Error::msg("a photo is missing from the project"))?;
                Ok(Photo {
                    name: s.name,
                    original: data.as_slice().into(),
                    settings: s.settings,
                })
            })
            .collect::<Result<Vec<_>>>()?;
        *self = Self {
            saved: photos.clone(),
            photos,
            project_path: Some(path.to_path_buf()),
            ..Self::default()
        };
        self.commit();
        Ok(())
    }

    fn save(&mut self, shell: &mut Shell, ask: bool) {
        match self.project_path.clone() {
            Some(path) if !ask => {
                let result = self.save_project(&path);
                shell.report(result, "Project saved");
            }
            _ => shell.save("save", "Save project…", "photos.pixel", &["pixel"]),
        }
    }

    fn library(&mut self, ui: &mut egui::Ui, shell: &mut Shell) {
        if widgets::primary_button(ui, &shell.t("Add photos…")).clicked() {
            shell.open_many("import", "Add photos…", IMAGE_EXTENSIONS);
        }
        let mut chosen = None;
        for (i, photo) in self.photos.iter().enumerate() {
            let row = egui::Button::selectable(i == self.current, &photo.name)
                .truncate()
                .min_size(egui::vec2(ui.available_width(), 30.0));
            if ui.add(row).clicked() {
                chosen = Some(i);
            }
        }
        if let Some(i) = chosen {
            self.select(i);
        }
        if !self.photos.is_empty() && ui.button(shell.t("Remove from library")).clicked() {
            self.remove();
        }
    }

    /// Chooses exposure and contrast for the current photo.
    pub fn auto_adjust(&mut self) -> Result<()> {
        let photo = self
            .photos
            .get_mut(self.current)
            .ok_or_else(|| Error::msg("there is no photo"))?;
        let source = pixel_media::images::decode(&photo.original)?;
        photo.settings = photo.settings.auto(&source);
        Ok(())
    }

    fn adjustments(&mut self, ui: &mut egui::Ui, shell: &mut Shell) {
        let copied = self.copied;
        let histogram = self.view.as_ref().map(|v| v.histogram);
        let Some(photo) = self.photos.get_mut(self.current) else {
            ui.weak(shell.t("Add photos to start."));
            return;
        };
        let s = &mut photo.settings;
        let mut auto = false;
        if let Some(bins) = histogram {
            let size = egui::vec2(ui.available_width(), 56.0);
            let (rect, _) = ui.allocate_exact_size(size, egui::Sense::hover());
            let width = rect.width() / bins.len() as f32;
            let color = ui.visuals().weak_text_color();
            for (i, v) in bins.iter().enumerate() {
                let left = rect.left() + i as f32 * width;
                let bar = egui::Rect::from_min_max(
                    egui::pos2(left, rect.bottom() - v * rect.height()),
                    egui::pos2(left + width, rect.bottom()),
                );
                ui.painter().rect_filled(bar, 0.0, color);
            }
        }
        let mut copy = false;
        ui.horizontal_wrapped(|ui| {
            for (name, preset) in develop::presets() {
                if ui.button(shell.t(name)).clicked() {
                    *s = s.with_look(preset);
                }
            }
        });
        ui.horizontal_wrapped(|ui| {
            auto = ui.button(shell.t("Auto")).clicked();
            if ui.button(shell.t("Reset")).clicked() {
                *s = Settings::default();
            }
            copy = ui.button(shell.t("Copy settings")).clicked();
            if let Some(look) = copied {
                if ui.button(shell.t("Paste settings")).clicked() {
                    *s = s.with_look(look);
                }
            }
        });
        if copy {
            self.copied = Some(*s);
        }
        if auto {
            if let Err(e) = self.auto_adjust() {
                shell.error(e);
            }
            return;
        }
        ui.separator();
        widgets::slider(
            ui,
            &shell.t("Exposure"),
            &mut s.exposure,
            -3.0..=3.0,
            false,
            |v| format!("{v:+.1} EV"),
        );
        for (label, value) in [
            ("Contrast", &mut s.contrast),
            ("Highlights", &mut s.highlights),
            ("Shadows", &mut s.shadows),
            ("Temperature", &mut s.temperature),
            ("Tint", &mut s.tint),
            ("Saturation", &mut s.saturation),
            ("Vibrance", &mut s.vibrance),
            ("Vignette", &mut s.vignette),
        ] {
            widgets::slider(ui, &shell.t(label), value, -1.0..=1.0, false, percent);
        }
        widgets::slider(
            ui,
            &shell.t("Sharpness"),
            &mut s.sharpness,
            0.0..=1.0,
            false,
            percent,
        );
        widgets::switch(ui, &mut s.monochrome, shell.t("Black and white"));
        ui.separator();
        ui.label(shell.t("Crop"));
        ui.horizontal_wrapped(|ui| {
            for (crop, name) in Crop::ALL {
                let name = if crop == Crop::Original {
                    shell.t(name)
                } else {
                    name.to_owned()
                };
                ui.selectable_value(&mut s.crop, crop, name);
            }
        });
        if s.crop != Crop::Original {
            widgets::slider(ui, "X", &mut s.crop_x, -1.0..=1.0, false, percent);
            widgets::slider(ui, "Y", &mut s.crop_y, -1.0..=1.0, false, percent);
        }
        ui.horizontal_wrapped(|ui| {
            if ui.button(shell.t("Rotate")).clicked() {
                s.turns = (s.turns + 1) % 4;
            }
            if ui.button(shell.t("Flip horizontal")).clicked() {
                s.flipped = !s.flipped;
            }
        });
    }

    fn refresh(&mut self, ctx: &egui::Context) {
        let Some(photo) = self.photos.get(self.current) else {
            self.view = None;
            return;
        };
        // "Before" keeps the cut and turns, so only the look changes.
        let settings = if self.before {
            photo.settings.with_look(Settings::default())
        } else {
            photo.settings
        };
        let fresh = self
            .view
            .as_ref()
            .is_some_and(|v| v.photo == self.current && v.settings == settings);
        if fresh && self.source.as_ref().is_some_and(|s| s.0 == self.current) {
            return;
        }
        if self.source.as_ref().is_none_or(|s| s.0 != self.current) {
            let Ok(full) = pixel_media::images::decode(&photo.original) else {
                return;
            };
            self.source = Some((self.current, full.fitted(PREVIEW, PREVIEW)));
        }
        let Some((_, source)) = &self.source else {
            return;
        };
        let picture = settings.apply(source);
        self.view = Some(View {
            photo: self.current,
            settings,
            histogram: develop::histogram(&picture),
            texture: pixel_ui::media::texture(ctx, "pixel-photo", &picture),
        });
    }
}

impl PixelApp for App {
    fn info(&self) -> AppInfo {
        INFO
    }

    fn panels(&self) -> Vec<PanelSpec> {
        vec![
            PanelSpec {
                id: "library",
                title: "Library",
                dock: Dock::Left,
                size: 200.0,
            },
            PanelSpec {
                id: "adjust",
                title: "Adjustments",
                dock: Dock::Right,
                size: 250.0,
            },
        ]
    }

    fn panel(&mut self, id: &str, ui: &mut egui::Ui, shell: &mut Shell) {
        match id {
            "library" => self.library(ui, shell),
            _ => self.adjustments(ui, shell),
        }
    }

    fn has_toolbar(&self) -> bool {
        false
    }

    fn workspace(&mut self, ui: &mut egui::Ui, shell: &mut Shell) {
        self.refresh(ui.ctx());
        let Some(view) = &self.view else {
            ui.centered_and_justified(|ui| {
                ui.heading(shell.t("Add photos to start."));
            });
            return;
        };
        let mut before = false;
        ui.vertical_centered(|ui| {
            before = ui
                .button(shell.t("Hold to see the original"))
                .is_pointer_button_down_on();
            let room = ui.available_size() - egui::vec2(24.0, 24.0);
            let size = view.texture.resolution_vec2();
            let scale = (room.x / size.x).min(room.y / size.y).max(0.01);
            ui.add_space(8.0);
            ui.image((view.texture.id(), size * scale));
        });
        if before != self.before {
            self.before = before;
            ui.ctx().request_repaint();
        }
    }

    fn menus(&mut self, ui: &mut egui::Ui, shell: &mut Shell) {
        ui.menu_button(shell.t("File"), |ui| {
            if ui.button(shell.t("New")).clicked() {
                *self = App::default();
                ui.close();
            }
            if ui.button(shell.t("Open project…")).clicked() {
                shell.open("open", "Open project…", &["pixel"]);
                ui.close();
            }
            if ui.button(shell.t("Save project…")).clicked() {
                self.save(shell, true);
                ui.close();
            }
            if ui.button(shell.t("Add photos…")).clicked() {
                shell.open_many("import", "Add photos…", IMAGE_EXTENSIONS);
                ui.close();
            }
            ui.separator();
            ui.add_enabled_ui(!self.photos.is_empty(), |ui| {
                if ui.button(shell.t("Export JPEG…")).clicked() {
                    shell.save("jpg", "Export JPEG…", "photo.jpg", &["jpg"]);
                    ui.close();
                }
                if ui.button(shell.t("Export PNG…")).clicked() {
                    shell.save("png", "Export PNG…", "photo.png", &["png"]);
                    ui.close();
                }
                if self.photos.len() > 1 && ui.button(shell.t("Export all…")).clicked() {
                    shell.save("all", "Export all…", "photos.zip", &["zip"]);
                    ui.close();
                }
            });
        });
    }

    fn status(&self) -> String {
        let mark = if self.unsaved() { " •" } else { "" };
        match self.photos.get(self.current) {
            Some(photo) => format!(
                "{}{mark}  |  {} / {}",
                photo.name,
                self.current + 1,
                self.photos.len()
            ),
            None => String::new(),
        }
    }

    fn update(&mut self, ctx: &egui::Context, shell: &mut Shell) {
        match self.exporting.as_ref().map(Job::poll) {
            Some(None) => ctx.request_repaint_after(std::time::Duration::from_millis(100)),
            Some(Some(outcome)) => {
                self.exporting = None;
                match outcome {
                    Some(Ok(path)) => {
                        shell.exported(&path);
                        shell.info(shell.t("Photos exported"));
                    }
                    Some(Err(e)) => shell.error(e),
                    None => shell.error("the export stopped unexpectedly"),
                }
            }
            None => {}
        }
        // A slider drag becomes one undo step when it ends.
        if !ctx.input(|i| i.pointer.any_down()) {
            self.commit();
        }
        if shell.shortcut(ctx, "edit.undo", "Ctrl+Z") {
            self.undo();
        }
        if shell.shortcut(ctx, "file.save", "Ctrl+S") {
            self.save(shell, false);
        }
    }

    fn snapshots(&mut self) -> Vec<Project> {
        if self.photos.is_empty() || (!self.unsaved() && self.project_path.is_none()) {
            return Vec::new();
        }
        let name = self.project_path.as_ref().and_then(|p| p.file_stem());
        let name = name.map_or("untitled".into(), |n| n.to_string_lossy());
        self.project(&name).into_iter().collect()
    }

    fn output_picture(&mut self) -> Option<pixel_renderer::Raster> {
        self.develop().ok()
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
            "import" => {
                if let Err(e) = self.import(&path) {
                    shell.error(e);
                }
            }
            "all" => self.exporting = Some(self.export_all(&path)),
            "jpg" | "png" => {
                let path = path.with_extension(tag);
                let result = self.develop().and_then(|image| {
                    if tag == "jpg" {
                        pixel_media::images::save_jpeg(&image, &path, 92)
                    } else {
                        pixel_media::images::save_png(&image, &path)
                    }
                });
                if result.is_ok() {
                    shell.exported(&path);
                }
                shell.report(result, "Copy exported");
            }
            _ => {}
        }
    }

    fn file_dropped(&mut self, path: PathBuf, shell: &mut Shell) {
        match kind_of(&path) {
            MediaKind::Project => self.file_chosen("open", path, shell),
            MediaKind::Image => self.file_chosen("import", path, shell),
            _ => shell.error(format!("Unsupported file: {}", path.display())),
        }
    }
}

#[cfg(all(target_os = "android", feature = "android-entry"))]
#[no_mangle]
fn android_main(app: pixel_ui::AndroidApp) {
    pixel_ui::run_android(app, App::default, ICON);
}
