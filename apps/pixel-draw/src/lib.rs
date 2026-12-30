//! PIXEL Draw: digital painting and image editing.

mod filters;

use filters::Filters;
use pixel_core::AppInfo;
use pixel_media::{documents, images, kind_of, MediaKind, IMAGE_EXTENSIONS};
use pixel_project::Project;
use pixel_renderer::{Document, History, Raster};
use pixel_ui::canvas::CanvasEditor;
use pixel_ui::{widgets, Dock, PanelSpec, PixelApp, Shell};
use std::path::{Path, PathBuf};

pub const ICON: &[u8] = include_bytes!("../../../shared/icons/pixel-draw.png");
pub const INFO: AppInfo = AppInfo {
    id: "pixel-draw",
    name: "PIXEL Draw",
    tagline: "Digital painting and image editing.",
    accent: [255, 107, 74],
};

struct CanvasDialog {
    width: usize,
    height: usize,
    white: bool,
    resize: bool,
}

pub struct App {
    pub doc: Document,
    pub history: History,
    pub editor: CanvasEditor,
    filters: Filters,
    dialog: Option<CanvasDialog>,
    project_path: Option<PathBuf>,
    saved_revision: u64,
    confirm_quit: bool,
    quitting: bool,
}

fn blank(width: usize, height: usize, white: bool) -> Document {
    let mut doc = Document::new(width, height);
    if white {
        doc.layers[0].name = "Background".into();
        doc.layers[0].raster = Raster::filled(doc.width, doc.height, [255; 4]);
        doc.add_layer("Layer 1");
    }
    doc
}

impl Default for App {
    fn default() -> Self {
        Self {
            doc: blank(1280, 800, true),
            history: History::default(),
            editor: CanvasEditor::default(),
            filters: Filters::default(),
            dialog: None,
            project_path: None,
            saved_revision: 0,
            confirm_quit: false,
            quitting: false,
        }
    }
}

impl App {
    /// True when there are changes that were not saved to a project or PNG.
    pub fn unsaved(&self) -> bool {
        self.history.revision() != self.saved_revision
    }

    /// Replaces the whole document; "Undo" brings the previous one back.
    fn replace(&mut self, doc: Document) {
        self.editor.finish_stroke(&mut self.history);
        self.history.snapshot(&self.doc);
        self.doc = doc;
        self.editor.invalidate();
        self.editor.fit();
    }

    fn open_project(&mut self, path: &Path) -> pixel_core::Result<()> {
        let project = Project::load(path).map_err(|e| pixel_core::Error::msg(e.to_string()))?;
        let doc = documents::restore(&project)?.swap_remove(0);
        self.replace(doc);
        // Projects from other apps are imported, never overwritten.
        self.project_path = (project.manifest.app_id == INFO.id).then(|| path.to_path_buf());
        self.saved_revision = self.history.revision();
        Ok(())
    }

    /// What saving under `name` would write.
    fn project(&self, name: &str) -> pixel_core::Result<Project> {
        let mut project = Project::new(INFO.id, name);
        documents::store(&mut project, &[&self.doc])?;
        Ok(project)
    }

    fn save_project(&mut self, path: &Path) -> pixel_core::Result<()> {
        self.editor.finish_stroke(&mut self.history);
        let path = path.with_extension("pixel");
        let name = path.file_stem().unwrap_or_default().to_string_lossy();
        let project = self.project(&name)?;
        project
            .save(&path)
            .map_err(|e| pixel_core::Error::msg(e.to_string()))?;
        self.project_path = Some(path);
        self.saved_revision = self.history.revision();
        Ok(())
    }

    /// Adds an image as a new layer at the top-left corner.
    fn import_image(&mut self, path: &Path) -> pixel_core::Result<()> {
        let image = images::load(path)?;
        self.editor.finish_stroke(&mut self.history);
        self.history.snapshot(&self.doc);
        let name = path.file_stem().unwrap_or_default().to_string_lossy();
        // Larger pictures are scaled down, so that none of them is cut off.
        let image = image.fitted(self.doc.width, self.doc.height);
        self.doc.add_layer(&name).raster.blit(&image);
        self.editor.invalidate();
        Ok(())
    }

    fn save(&mut self, shell: &mut Shell, ask: bool) {
        match self.project_path.clone() {
            Some(path) if !ask => {
                let result = self.save_project(&path);
                shell.report(result, "Project saved");
            }
            _ => shell.save("save", "Save project…", "drawing.pixel", &["pixel"]),
        }
    }

    fn canvas_dialog(&mut self, ctx: &egui::Context, shell: &Shell) {
        let Some(d) = &mut self.dialog else {
            return;
        };
        let title = if d.resize {
            "Canvas size"
        } else {
            "New canvas"
        };
        let max = ctx.input(|i| i.max_texture_side).min(Raster::MAX_SIDE);
        let mut done = None;
        egui::Modal::new(egui::Id::unique("pixel-draw-canvas")).show(ctx, |ui| {
            ui.heading(shell.t(title));
            for (label, value) in [("Width", &mut d.width), ("Height", &mut d.height)] {
                let mut pixels = *value as f32;
                let range = 16.0..=max as f32;
                let text = |v: f32| format!("{v:.0} px");
                if widgets::slider(ui, &shell.t(label), &mut pixels, range, true, text).changed() {
                    *value = pixels.round() as usize;
                }
            }
            if !d.resize {
                pixel_ui::widgets::switch(ui, &mut d.white, shell.t("White background"));
            }
            ui.horizontal(|ui| {
                if ui.button(shell.t("Cancel")).clicked() {
                    done = Some(false);
                }
                let confirm = if d.resize { "OK" } else { "Create" };
                if widgets::primary_button(ui, &shell.t(confirm)).clicked() {
                    done = Some(true);
                }
            });
        });
        let Some(accepted) = done else {
            return;
        };
        let Some(d) = self.dialog.take() else {
            return;
        };
        if !accepted {
            return;
        }
        if d.resize {
            self.editor.finish_stroke(&mut self.history);
            self.history.snapshot(&self.doc);
            self.doc.resize(d.width, d.height);
            self.editor.invalidate();
            self.editor.fit();
        } else {
            self.replace(blank(d.width, d.height, d.white));
            self.project_path = None;
        }
    }

    /// Asks before closing the window with unsaved work.
    fn guard_quit(&mut self, ctx: &egui::Context, shell: &Shell) {
        if ctx.input(|i| i.viewport().close_requested()) && self.unsaved() && !self.quitting {
            ctx.send_viewport_cmd(egui::ViewportCommand::CancelClose);
            self.confirm_quit = true;
        }
        if !self.confirm_quit {
            return;
        }
        egui::Modal::new(egui::Id::unique("pixel-draw-quit")).show(ctx, |ui| {
            ui.heading(shell.t("There are unsaved changes"));
            ui.horizontal(|ui| {
                if ui.button(shell.t("Cancel")).clicked() {
                    self.confirm_quit = false;
                }
                if ui.button(shell.t("Quit without saving")).clicked() {
                    self.quitting = true;
                    ctx.send_viewport_cmd(egui::ViewportCommand::Close);
                }
            });
        });
    }
}

impl PixelApp for App {
    fn info(&self) -> AppInfo {
        INFO
    }

    fn panels(&self) -> Vec<PanelSpec> {
        let panel = |id, title, dock, size| PanelSpec {
            id,
            title,
            dock,
            size,
        };
        vec![
            panel("color", "Color", Dock::Left, 230.0),
            panel("brushes", "Brushes", Dock::Left, 230.0),
            panel("layers", "Layers", Dock::Right, 250.0),
            panel("properties", "Properties", Dock::Right, 250.0),
        ]
    }

    fn panel(&mut self, id: &str, ui: &mut egui::Ui, shell: &mut Shell) {
        match id {
            "color" => self.editor.color_panel(ui),
            "brushes" => self.editor.brush_panel(ui, shell),
            "layers" => self
                .editor
                .layers_panel(ui, shell, &mut self.doc, &mut self.history),
            _ => {
                ui.label(format!("{} × {} px", self.doc.width, self.doc.height));
                ui.horizontal_wrapped(|ui| {
                    type Turn = fn(&mut pixel_renderer::Document);
                    let turns: [(&str, Turn); 3] = [
                        ("Rotate left", |d| d.rotate(false)),
                        ("Rotate right", |d| d.rotate(true)),
                        ("Flip canvas", pixel_renderer::Document::mirror),
                    ];
                    for (label, turn) in turns {
                        if ui.button(shell.t(label)).clicked() {
                            self.editor.finish_stroke(&mut self.history);
                            self.history.snapshot(&self.doc);
                            turn(&mut self.doc);
                            self.editor.invalidate();
                        }
                    }
                });
                let selected = self.editor.selection.is_some();
                if ui
                    .add_enabled(selected, egui::Button::new(shell.t("Crop to selection")))
                    .clicked()
                {
                    self.editor
                        .crop_to_selection(&mut self.doc, &mut self.history);
                }
                if selected {
                    ui.weak(shell.t("Selection"));
                    for (label, horizontal) in [("Flip horizontal", true), ("Flip vertical", false)]
                    {
                        if ui.button(shell.t(label)).clicked() {
                            self.editor.flip_selection(
                                &mut self.doc,
                                &mut self.history,
                                horizontal,
                            );
                        }
                    }
                }
                if ui.button(shell.t("Resize canvas")).clicked() {
                    self.dialog = Some(CanvasDialog {
                        width: self.doc.width,
                        height: self.doc.height,
                        white: false,
                        resize: true,
                    });
                }
            }
        }
    }

    fn workspace(&mut self, ui: &mut egui::Ui, _shell: &mut Shell) {
        self.editor.show(ui, &mut self.doc, &mut self.history);
    }

    fn toolbar(&mut self, ui: &mut egui::Ui, shell: &mut Shell) {
        self.editor
            .toolbar(ui, shell, &mut self.doc, &mut self.history);
    }

    fn menus(&mut self, ui: &mut egui::Ui, shell: &mut Shell) {
        ui.menu_button(shell.t("File"), |ui| {
            if ui.button(shell.t("New canvas")).clicked() {
                self.new_dialog();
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
            ui.separator();
            if ui.button(shell.t("Import image…")).clicked() {
                shell.open("import", "Import image…", IMAGE_EXTENSIONS);
                ui.close();
            }
            if ui.button(shell.t("Export PNG…")).clicked() {
                shell.save("export", "Export PNG…", "drawing.png", &["png"]);
                ui.close();
            }
        });
        self.filters.menu(
            ui,
            shell,
            &mut self.doc,
            &mut self.history,
            &mut self.editor,
        );
    }

    fn status(&self) -> String {
        let name = self
            .project_path
            .as_ref()
            .and_then(|p| p.file_name())
            .map_or_else(|| "untitled".into(), |n| n.to_string_lossy().into_owned());
        let mark = if self.unsaved() { " •" } else { "" };
        format!(
            "{name}{mark}  |  {} × {} px",
            self.doc.width, self.doc.height
        )
    }

    fn update(&mut self, ctx: &egui::Context, shell: &mut Shell) {
        self.canvas_dialog(ctx, shell);
        self.guard_quit(ctx, shell);
        self.editor
            .shortcuts(ctx, shell, &mut self.doc, &mut self.history);
        if shell.shortcut(ctx, "file.save", "Ctrl+S") {
            self.save(shell, false);
        }
        if shell.shortcut(ctx, "file.open", "Ctrl+O") {
            shell.open("open", "Open project…", &["pixel"]);
        }
        if shell.shortcut(ctx, "file.new", "Ctrl+N") {
            self.new_dialog();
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
        Some(self.doc.flatten())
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
                if let Err(e) = self.import_image(&path) {
                    shell.error(e);
                }
            }
            "export" => {
                self.editor.finish_stroke(&mut self.history);
                let result = images::save_png(&self.doc.flatten(), &path.with_extension("png"));
                if result.is_ok() {
                    self.saved_revision = self.history.revision();
                }
                shell.report(result, "PNG exported");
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

impl App {
    fn new_dialog(&mut self) {
        self.dialog = Some(CanvasDialog {
            width: 1280,
            height: 800,
            white: true,
            resize: false,
        });
    }
}

#[cfg(all(target_os = "android", feature = "android-entry"))]
#[no_mangle]
fn android_main(app: pixel_ui::AndroidApp) {
    pixel_ui::run_android(app, App::default, ICON);
}
