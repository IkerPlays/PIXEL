//! PIXEL QR: make QR codes and read them from pictures.

pub mod code;

use code::{Code, Kind};
use pixel_core::{AppInfo, Error, Result};
use pixel_media::{kind_of, MediaKind, IMAGE_EXTENSIONS};
use pixel_project::Project;
use pixel_ui::{widgets, Dock, PanelSpec, PixelApp, Shell};
use std::io::Write;
use std::path::{Path, PathBuf};

pub const ICON: &[u8] = include_bytes!("../../../shared/icons/pixel-qr.png");
pub const INFO: AppInfo = AppInfo {
    id: "pixel-qr",
    name: "PIXEL QR",
    tagline: "Make QR codes and read them from pictures.",
    accent: [150, 130, 240],
};

const ENTRY: &str = "code.json";
/// The most codes one list makes.
const MAX_LIST: usize = 500;

#[derive(Default)]
pub struct App {
    pub code: Code,
    saved: Code,
    project_path: Option<PathBuf>,
    /// What the last picture read said.
    pub found: Vec<String>,
    /// The preview and what it was drawn from.
    preview: Option<(Code, Option<egui::TextureHandle>)>,
    /// The lines of a list, waiting for the place to save their codes.
    list: Vec<String>,
}

impl App {
    pub fn unsaved(&self) -> bool {
        self.code != self.saved
    }

    /// What saving under `name` would write.
    fn project(&self, name: &str) -> Result<Project> {
        let mut project = Project::new(INFO.id, name);
        let json = serde_json::to_vec_pretty(&self.code).map_err(|e| Error::msg(e.to_string()))?;
        project.entries.insert(ENTRY.into(), json);
        Ok(project)
    }

    pub fn save_project(&mut self, path: &Path) -> Result<()> {
        let path = path.with_extension("pixel");
        let name = path.file_stem().unwrap_or_default().to_string_lossy();
        let project = self.project(&name)?;
        project.save(&path).map_err(|e| Error::msg(e.to_string()))?;
        self.project_path = Some(path);
        self.saved = self.code.clone();
        Ok(())
    }

    pub fn open_project(&mut self, path: &Path) -> Result<()> {
        let project = Project::load(path).map_err(|e| Error::msg(e.to_string()))?;
        let bytes = project
            .entries
            .get(ENTRY)
            .ok_or_else(|| Error::msg("the project has no code"))?;
        let code: Code =
            serde_json::from_slice(bytes).map_err(|e| Error::msg(format!("invalid code: {e}")))?;
        *self = Self {
            saved: code.clone(),
            code,
            project_path: Some(path.to_path_buf()),
            ..Self::default()
        };
        Ok(())
    }

    /// Takes a text file with what each code says, one per line.
    pub fn read_list(&mut self, path: &Path) -> Result<usize> {
        let too_big = std::fs::metadata(path)?.len() > 1 << 20;
        let text = (!too_big).then(|| std::fs::read(path)).transpose()?;
        let lines: Vec<String> = text
            .map(|bytes| pixel_core::decode_text(&bytes))
            .unwrap_or_default()
            .trim_start_matches('\u{feff}')
            .lines()
            .map(str::trim)
            .filter(|l| !l.is_empty())
            .map(str::to_owned)
            .collect();
        if lines.is_empty() || lines.len() > MAX_LIST {
            return Err(Error::msg(format!(
                "the list must have between 1 and {MAX_LIST} lines"
            )));
        }
        self.list = lines;
        Ok(self.list.len())
    }

    /// Writes a ZIP with one picture per line of the list, all with the current
    /// kind and look. Each line takes the place of the first field.
    pub fn export_list(&self, path: &Path) -> Result<()> {
        let fail = |e: zip::result::ZipError| Error::msg(e.to_string());
        let mut zip = zip::ZipWriter::new(std::io::Cursor::new(Vec::new()));
        // PNG is already compressed.
        let options = zip::write::SimpleFileOptions::default()
            .compression_method(zip::CompressionMethod::Stored);
        for (i, line) in self.list.iter().enumerate() {
            let mut code = self.code.clone();
            code.fields[0] = line.clone();
            let picture = pixel_media::images::encode_png(&code.picture()?)?;
            zip.start_file(format!("qr-{:03}.png", i + 1), options)
                .map_err(fail)?;
            zip.write_all(&picture)?;
        }
        let bytes = zip.finish().map_err(fail)?.into_inner();
        pixel_core::write_atomic(&path.with_extension("zip"), &bytes)
    }

    /// Looks for codes in a picture file.
    pub fn read_picture(&mut self, path: &Path) -> Result<()> {
        let image = pixel_media::images::load(path)?;
        self.found = code::read(&image);
        if self.found.is_empty() {
            return Err(Error::msg("no QR code was found in the picture"));
        }
        Ok(())
    }

    fn content(&mut self, ui: &mut egui::Ui, shell: &mut Shell) {
        ui.horizontal_wrapped(|ui| {
            for kind in Kind::ALL {
                if ui
                    .selectable_label(self.code.kind == kind, shell.t(kind.label()))
                    .clicked()
                {
                    self.code.kind = kind;
                    self.code.fields = Default::default();
                }
            }
        });
        for (i, label) in self.code.kind.fields().iter().enumerate() {
            ui.weak(shell.t(label));
            let multiline = matches!((self.code.kind, i), (Kind::Text, 0) | (Kind::Email, 2));
            let field = &mut self.code.fields[i];
            let edit = if multiline {
                egui::TextEdit::multiline(field)
            } else {
                egui::TextEdit::singleline(field)
            };
            ui.add(
                edit.background_color(ui.visuals().widgets.inactive.weak_bg_fill)
                    .desired_width(f32::INFINITY),
            );
        }
        ui.separator();
        if ui.button(shell.t("Codes from a list…")).clicked() {
            shell.open("list", "Codes from a list…", &["txt", "csv"]);
        }
        ui.weak(shell.t("A text file, one code per line."));
        if ui.button(shell.t("Read a picture…")).clicked() {
            shell.open("read", "Read a picture…", IMAGE_EXTENSIONS);
        }
    }

    fn style(&mut self, ui: &mut egui::Ui, shell: &mut Shell) {
        for (label, color) in [
            ("Color", &mut self.code.dark),
            ("Background", &mut self.code.light),
        ] {
            ui.horizontal(|ui| {
                ui.color_edit_button_srgb(color);
                ui.label(shell.t(label));
            });
        }
        widgets::switch(ui, &mut self.code.dots, shell.t("Round dots"));
        let mut level = f32::from(self.code.level);
        let names = ["7%", "15%", "25%", "30%"];
        widgets::slider(
            ui,
            &shell.t("Damage resistance"),
            &mut level,
            0.0..=3.0,
            false,
            |v| names[v.round().clamp(0.0, 3.0) as usize].to_owned(),
        );
        self.code.level = level.round() as u8;
        let mut margin = self.code.margin as f32;
        widgets::slider(ui, &shell.t("Margin"), &mut margin, 0.0..=8.0, false, |v| {
            format!("{v:.0}")
        });
        self.code.margin = margin.round() as u32;
        if self.code.hard_to_read() {
            ui.colored_label(
                ui.visuals().warn_fg_color,
                shell.t("Low contrast: some phones may not read it."),
            );
        }
        ui.separator();
        ui.add_enabled_ui(self.code.payload().is_some(), |ui| {
            if widgets::primary_button(ui, &shell.t("Export PNG…")).clicked() {
                shell.save("png", "Export PNG…", "qr.png", &["png"]);
            }
            if ui.button(shell.t("Export SVG…")).clicked() {
                shell.save("svg", "Export SVG…", "qr.svg", &["svg"]);
            }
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
                id: "content",
                title: "Content",
                dock: Dock::Left,
                size: 260.0,
            },
            PanelSpec {
                id: "style",
                title: "Style",
                dock: Dock::Right,
                size: 230.0,
            },
        ]
    }

    fn panel(&mut self, id: &str, ui: &mut egui::Ui, shell: &mut Shell) {
        match id {
            "content" => self.content(ui, shell),
            _ => self.style(ui, shell),
        }
    }

    fn has_toolbar(&self) -> bool {
        false
    }

    fn workspace(&mut self, ui: &mut egui::Ui, shell: &mut Shell) {
        if self.preview.as_ref().is_none_or(|(c, _)| *c != self.code) {
            let texture = self
                .code
                .picture()
                .ok()
                .map(|image| pixel_ui::media::texture(ui.ctx(), "pixel-qr", &image));
            self.preview = Some((self.code.clone(), texture));
        }
        egui::ScrollArea::vertical()
            .auto_shrink([false, false])
            .show(ui, |ui| {
                ui.vertical_centered(|ui| {
                    ui.add_space(24.0);
                    let side = (ui.available_width() - 48.0).clamp(120.0, 460.0);
                    match self.preview.as_ref().and_then(|(_, t)| t.as_ref()) {
                        Some(texture) => {
                            ui.image((texture.id(), egui::vec2(side, side)));
                        }
                        None if self.code.payload().is_some() => {
                            ui.heading(shell.t("Too much text for one code."));
                        }
                        None => {
                            ui.add_space(side / 3.0);
                            ui.heading(shell.t("Type something to make a code."));
                        }
                    }
                    for text in &self.found {
                        ui.add_space(12.0);
                        widgets::card(ui).show(ui, |ui| {
                            ui.set_max_width(side);
                            ui.add(egui::Label::new(text).wrap().selectable(true));
                            if ui.button(shell.t("Copy")).clicked() {
                                ui.ctx().copy_text(text.clone());
                            }
                        });
                    }
                });
            });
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
                shell.save("save", "Save project…", "code.pixel", &["pixel"]);
                ui.close();
            }
        });
    }

    fn status(&self) -> String {
        let length = self.code.payload().map_or(0, |p| p.len());
        let mark = if self.unsaved() { " •" } else { "" };
        format!("{length} B{mark}")
    }

    fn update(&mut self, ctx: &egui::Context, shell: &mut Shell) {
        if shell.shortcut(ctx, "file.save", "Ctrl+S") {
            match self.project_path.clone() {
                Some(path) => {
                    let result = self.save_project(&path);
                    shell.report(result, "Project saved");
                }
                None => shell.save("save", "Save project…", "code.pixel", &["pixel"]),
            }
        }
    }

    fn snapshots(&mut self) -> Vec<Project> {
        if !self.unsaved() && self.project_path.is_none() {
            return Vec::new();
        }
        let name = self.project_path.as_ref().and_then(|p| p.file_stem());
        let name = name.map_or("untitled".into(), |n| n.to_string_lossy());
        self.project(&name).into_iter().collect()
    }

    fn output_picture(&mut self) -> Option<pixel_renderer::Raster> {
        self.code.picture().ok()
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
            "list" => match self.read_list(&path) {
                Ok(_) => shell.save("zip", "Codes from a list…", "codes.zip", &["zip"]),
                Err(e) => shell.error(e),
            },
            "zip" => {
                let result = self.export_list(&path);
                if result.is_ok() {
                    shell.exported(&path.with_extension("zip"));
                }
                shell.report(result, "Copy exported");
            }
            "read" => {
                if let Err(e) = self.read_picture(&path) {
                    shell.error(e);
                }
            }
            "png" | "svg" => {
                let path = path.with_extension(tag);
                let result = if tag == "svg" {
                    self.code
                        .svg()
                        .and_then(|svg| std::fs::write(&path, svg).map_err(Error::from))
                } else {
                    self.code
                        .picture()
                        .and_then(|image| pixel_media::images::save_png(&image, &path))
                };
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
            MediaKind::Image => self.file_chosen("read", path, shell),
            _ => shell.error(format!("Unsupported file: {}", path.display())),
        }
    }
}

#[cfg(all(target_os = "android", feature = "android-entry"))]
#[no_mangle]
fn android_main(app: pixel_ui::AndroidApp) {
    pixel_ui::run_android(app, App::default, ICON);
}
