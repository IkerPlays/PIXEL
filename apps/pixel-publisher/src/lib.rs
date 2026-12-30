//! PIXEL Publisher: page layout for magazines, books and posters.

pub mod layout;

use layout::{Align, Content, Frame, Page, Paper, Publication};
use pixel_core::{AppInfo, Error, Result};
use pixel_media::{kind_of, pdf, MediaKind, IMAGE_EXTENSIONS};
use pixel_project::{AssetRef, Project};
use pixel_renderer::Raster;
use pixel_ui::{boxes, widgets, Dock, PanelSpec, PixelApp, Shell};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::Arc;

pub const ICON: &[u8] = include_bytes!("../../../shared/icons/pixel-publisher.png");
pub const INFO: AppInfo = AppInfo {
    id: "pixel-publisher",
    name: "PIXEL Publisher",
    tagline: "Lay out magazines, books and posters.",
    accent: [225, 80, 80],
};

const ENTRY: &str = "publication.json";
const FOLDER: &str = "pictures/";
const UNDO: usize = 100;
/// Pixels per point on screen and in the PDF (150 dots per inch).
const SCREEN: f32 = 1.5;
const PRINT: f32 = 150.0 / 72.0;

#[derive(Default)]
pub struct App {
    pub publication: Publication,
    saved: Publication,
    pub pictures: BTreeMap<String, Arc<[u8]>>,
    decoded: BTreeMap<String, Raster>,
    pub page: usize,
    pub selected: Option<usize>,
    drag: boxes::Drag,
    project_path: Option<PathBuf>,
    view: Option<(Publication, usize, egui::TextureHandle)>,
    undo: Vec<Publication>,
    committed: Publication,
}

impl App {
    pub fn unsaved(&self) -> bool {
        self.publication != self.saved
    }

    fn frame(&mut self) -> Option<&mut Frame> {
        let index = self.selected?;
        self.publication
            .pages
            .get_mut(self.page)?
            .frames
            .get_mut(index)
    }

    pub fn add(&mut self, content: Content) {
        let (w, h) = self.publication.paper.points();
        let color = match content {
            Content::Box => [220, 90, 80],
            _ => [24, 24, 30],
        };
        let frames = &mut self.publication.pages[self.page].frames;
        let offset = (frames.len() % 6) as f32 * 14.0;
        frames.push(Frame {
            area: [w * 0.15 + offset, h * 0.2 + offset, w * 0.5, h * 0.25],
            color,
            content,
        });
        self.selected = Some(frames.len() - 1);
    }

    pub fn remove(&mut self) {
        if let Some(i) = self.selected.take() {
            let frames = &mut self.publication.pages[self.page].frames;
            if i < frames.len() {
                frames.remove(i);
            }
        }
    }

    /// Draws the selected frame over or under the others.
    pub fn raise(&mut self, up: bool) {
        let Some(i) = self.selected else {
            return;
        };
        let frames = &mut self.publication.pages[self.page].frames;
        let to = if up {
            (i + 1).min(frames.len().saturating_sub(1))
        } else {
            i.saturating_sub(1)
        };
        if i < frames.len() {
            frames.swap(i, to);
            self.selected = Some(to);
        }
    }

    pub fn go(&mut self, page: usize) {
        self.page = page.min(self.publication.pages.len() - 1);
        self.selected = None;
    }

    pub fn add_page(&mut self) {
        self.publication
            .pages
            .insert(self.page + 1, Page::default());
        self.go(self.page + 1);
    }

    /// Puts a copy of the current page after it and opens the copy.
    pub fn duplicate_page(&mut self) {
        let page = self.publication.pages[self.page].clone();
        self.publication.pages.insert(self.page + 1, page);
        self.go(self.page + 1);
    }

    /// Moves the current page one place towards the start or the end.
    pub fn move_page(&mut self, later: bool) {
        let to = if later {
            self.page + 1
        } else {
            self.page.wrapping_sub(1)
        };
        if to < self.publication.pages.len() {
            self.publication.pages.swap(self.page, to);
            self.go(to);
        }
    }

    pub fn remove_page(&mut self) {
        if self.publication.pages.len() > 1 {
            self.publication.pages.remove(self.page);
            self.go(self.page);
        }
    }

    pub fn commit(&mut self) {
        if self.publication != self.committed {
            self.undo.push(std::mem::replace(
                &mut self.committed,
                self.publication.clone(),
            ));
            if self.undo.len() > UNDO {
                self.undo.remove(0);
            }
        }
    }

    pub fn undo(&mut self) {
        self.commit();
        if let Some(publication) = self.undo.pop() {
            self.publication = publication.clone();
            self.committed = publication;
            self.go(self.page);
        }
    }

    /// Puts a picture file in the selected picture frame, or in a new one.
    pub fn add_picture(&mut self, path: &Path) -> Result<()> {
        if std::fs::metadata(path)?.len() > 64 << 20 {
            return Err(Error::msg("the picture is too large"));
        }
        let bytes = std::fs::read(path)?;
        let image = pixel_media::images::decode(&bytes)?;
        let name = self
            .pictures
            .iter()
            .find(|(_, v)| ***v == *bytes)
            .map(|(k, _)| k.clone())
            .unwrap_or_else(|| {
                let extension = path
                    .extension()
                    .map_or_else(|| "img".into(), |e| e.to_string_lossy().to_lowercase());
                format!("{}.{extension}", self.pictures.len() + 1)
            });
        self.pictures.insert(name.clone(), bytes.into());
        self.decoded.insert(name.clone(), image);
        match self.frame().map(|f| &mut f.content) {
            Some(Content::Picture { name: old }) => *old = name,
            _ => self.add(Content::Picture { name }),
        }
        self.view = None;
        Ok(())
    }

    pub fn render(&self, page: usize, scale: f32) -> Raster {
        let flow = layout::flow(&self.publication);
        layout::render(&self.publication, page, scale, &self.decoded, &flow)
    }

    pub fn export_pdf(&self) -> Result<Vec<u8>> {
        let flow = layout::flow(&self.publication);
        let points = self.publication.paper.points();
        let pages = (0..self.publication.pages.len())
            .map(|i| {
                let image = layout::render(&self.publication, i, PRINT, &self.decoded, &flow);
                Ok(pdf::Page {
                    jpeg: pixel_media::images::encode_jpeg(&image, 90)?,
                    pixels: (image.width, image.height),
                    points,
                    text: layout::text_lines(&self.publication, i, &flow),
                })
            })
            .collect::<Result<Vec<_>>>()?;
        Ok(pdf::write(&pages))
    }

    fn project(&self, name: &str) -> Result<Project> {
        let mut project = Project::new(INFO.id, name);
        let json =
            serde_json::to_vec_pretty(&self.publication).map_err(|e| Error::msg(e.to_string()))?;
        project.entries.insert(ENTRY.into(), json);
        for (name, bytes) in &self.pictures {
            let path = format!("{FOLDER}{name}");
            project.entries.insert(path.clone(), bytes.to_vec());
            project.manifest.assets.push(AssetRef {
                name: name.clone(),
                path,
                kind: "picture".into(),
                external: false,
            });
        }
        Ok(project)
    }

    pub fn save_project(&mut self, path: &Path) -> Result<()> {
        let path = path.with_extension("pixel");
        let name = path.file_stem().unwrap_or_default().to_string_lossy();
        let project = self.project(&name)?;
        project.save(&path).map_err(|e| Error::msg(e.to_string()))?;
        self.project_path = Some(path);
        self.saved = self.publication.clone();
        Ok(())
    }

    pub fn open_project(&mut self, path: &Path) -> Result<()> {
        let project = Project::load(path).map_err(|e| Error::msg(e.to_string()))?;
        let bytes = project
            .entries
            .get(ENTRY)
            .ok_or_else(|| Error::msg("the project has no publication"))?;
        let publication: Publication = serde_json::from_slice(bytes)
            .map_err(|e| Error::msg(format!("invalid publication: {e}")))?;
        if publication.pages.is_empty() {
            return Err(Error::msg("the publication has no pages"));
        }
        let mut pictures = BTreeMap::new();
        let mut decoded = BTreeMap::new();
        for (entry, data) in &project.entries {
            if let Some(name) = entry.strip_prefix(FOLDER) {
                decoded.insert(name.to_owned(), pixel_media::images::decode(data)?);
                pictures.insert(name.to_owned(), Arc::from(data.as_slice()));
            }
        }
        *self = Self {
            saved: publication.clone(),
            committed: publication.clone(),
            publication,
            pictures,
            decoded,
            project_path: Some(path.to_path_buf()),
            ..Self::default()
        };
        Ok(())
    }

    fn save(&mut self, shell: &mut Shell, ask: bool) {
        match self.project_path.clone() {
            Some(path) if !ask => {
                let result = self.save_project(&path);
                shell.report(result, "Project saved");
            }
            _ => shell.save("save", "Save project…", "publication.pixel", &["pixel"]),
        }
    }

    fn pages(&mut self, ui: &mut egui::Ui, shell: &mut Shell) {
        ui.horizontal_wrapped(|ui| {
            if widgets::primary_button(ui, &shell.t("New page")).clicked() {
                self.add_page();
            }
            if ui.button(shell.t("Delete")).clicked() {
                self.remove_page();
            }
            if ui.button(shell.t("Duplicate")).clicked() {
                self.duplicate_page();
            }
            if ui.button(shell.t("Earlier")).clicked() {
                self.move_page(false);
            }
            if ui.button(shell.t("Later")).clicked() {
                self.move_page(true);
            }
        });
        ui.horizontal_wrapped(|ui| {
            for i in 0..self.publication.pages.len() {
                if ui
                    .selectable_label(i == self.page, format!(" {} ", i + 1))
                    .clicked()
                {
                    self.go(i);
                }
            }
        });
        ui.separator();
        ui.label(shell.t("Paper"));
        ui.horizontal_wrapped(|ui| {
            for (paper, name) in Paper::ALL {
                ui.selectable_value(&mut self.publication.paper, paper, shell.t(name));
            }
        });
        widgets::switch(ui, &mut self.publication.numbers, shell.t("Page numbers"));
        ui.separator();
        ui.label(shell.t("Start from a template"));
        ui.horizontal_wrapped(|ui| {
            for name in ["Magazine", "Book", "Poster"] {
                if ui.button(shell.t(name)).clicked() {
                    // Undo brings the old pages back.
                    self.commit();
                    self.publication = layout::template(name);
                    self.go(0);
                }
            }
        });
    }

    fn properties(&mut self, ui: &mut egui::Ui, shell: &mut Shell) {
        ui.horizontal_wrapped(|ui| {
            if ui.button(shell.t("Add text")).clicked() {
                let text = shell.t("Text");
                self.add(Frame::text([0.0; 4], &text, 14.0).content);
            }
            if ui.button(shell.t("Choose picture…")).clicked() {
                shell.open("picture", "Choose picture…", IMAGE_EXTENSIONS);
            }
            if ui.button(shell.t("Add box")).clicked() {
                self.add(Content::Box);
            }
        });
        if self.selected.is_none() {
            ui.weak(shell.t("Click a frame on the page to edit it."));
            return;
        }
        ui.horizontal_wrapped(|ui| {
            if ui.button(shell.t("Move up")).clicked() {
                self.raise(true);
            }
            if ui.button(shell.t("Move down")).clicked() {
                self.raise(false);
            }
            if ui.button(shell.t("Delete")).clicked() {
                self.remove();
            }
        });
        let overflow = self.selected.is_some_and(|i| {
            layout::flow(&self.publication)
                .overflow
                .contains(&(self.page, i))
        });
        let Some(frame) = self.frame() else {
            return;
        };
        ui.separator();
        if !matches!(frame.content, Content::Picture { .. }) {
            ui.horizontal(|ui| {
                ui.color_edit_button_srgb(&mut frame.color);
                ui.label(shell.t("Color"));
            });
        }
        if let Content::Text {
            text,
            size,
            columns,
            align,
            continues,
        } = &mut frame.content
        {
            widgets::slider(ui, &shell.t("Size"), size, 6.0..=160.0, true, |v| {
                format!("{v:.0} pt")
            });
            let mut n = f32::from(*columns);
            widgets::slider(ui, &shell.t("Columns"), &mut n, 1.0..=4.0, false, |v| {
                format!("{v:.0}")
            });
            *columns = n.round() as u8;
            ui.horizontal_wrapped(|ui| {
                for (value, label) in [
                    (Align::Left, "Left"),
                    (Align::Center, "Center"),
                    (Align::Right, "Right"),
                ] {
                    ui.selectable_value(align, value, shell.t(label));
                }
            });
            widgets::switch(ui, continues, shell.t("Continue the previous text"));
            if overflow {
                ui.colored_label(
                    ui.visuals().warn_fg_color,
                    shell.t("Some text does not fit."),
                );
            }
            if !*continues {
                ui.add(
                    egui::TextEdit::multiline(text)
                        .background_color(ui.visuals().widgets.inactive.weak_bg_fill)
                        .desired_rows(8)
                        .desired_width(f32::INFINITY),
                );
            }
        }
    }
}

impl PixelApp for App {
    fn info(&self) -> AppInfo {
        INFO
    }

    fn panels(&self) -> Vec<PanelSpec> {
        vec![
            PanelSpec {
                id: "pages",
                title: "Pages",
                dock: Dock::Left,
                size: 210.0,
            },
            PanelSpec {
                id: "frame",
                title: "Frame",
                dock: Dock::Right,
                size: 260.0,
            },
        ]
    }

    fn panel(&mut self, id: &str, ui: &mut egui::Ui, shell: &mut Shell) {
        match id {
            "pages" => self.pages(ui, shell),
            _ => self.properties(ui, shell),
        }
    }

    fn has_toolbar(&self) -> bool {
        false
    }

    fn workspace(&mut self, ui: &mut egui::Ui, _shell: &mut Shell) {
        // While dragging, the picture follows only when the pointer rests.
        let moving = ui.input(|i| i.pointer.is_moving() && i.pointer.any_down());
        let stale = self
            .view
            .as_ref()
            .is_none_or(|(p, n, _)| *p != self.publication || *n != self.page);
        let missing = self.view.as_ref().is_none_or(|v| v.1 != self.page);
        if missing || (stale && !moving) {
            let image = self.render(self.page, SCREEN);
            let texture = pixel_ui::media::texture(ui.ctx(), "pixel-publisher", &image);
            self.view = Some((self.publication.clone(), self.page, texture));
        }
        let Some((_, _, texture)) = &self.view else {
            return;
        };
        let areas: Vec<[f32; 4]> = self.publication.pages[self.page]
            .frames
            .iter()
            .map(|f| f.area)
            .collect();
        let (w, h) = self.publication.paper.points();
        let room = ui.available_size() - egui::vec2(24.0, 24.0);
        let outcome = ui
            .vertical_centered(|ui| {
                ui.add_space(12.0);
                boxes::show(
                    ui,
                    texture,
                    egui::vec2(w, h),
                    room,
                    &areas,
                    self.selected,
                    &mut self.drag,
                )
            })
            .inner;
        if let Some(picked) = outcome.picked {
            self.selected = picked;
        }
        if let (Some(area), Some(frame)) = (outcome.moved, self.frame()) {
            frame.area = area;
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
            ui.separator();
            if ui.button(shell.t("Export PDF…")).clicked() {
                shell.save("pdf", "Export PDF…", "publication.pdf", &["pdf"]);
                ui.close();
            }
            if ui.button(shell.t("Export PNG…")).clicked() {
                shell.save("png", "Export PNG…", "page.png", &["png"]);
                ui.close();
            }
        });
    }

    fn status(&self) -> String {
        let mark = if self.unsaved() { " •" } else { "" };
        format!("{} / {}{mark}", self.page + 1, self.publication.pages.len())
    }

    fn update(&mut self, ctx: &egui::Context, shell: &mut Shell) {
        if !ctx.input(|i| i.pointer.any_down()) && !ctx.egui_wants_keyboard_input() {
            self.commit();
        }
        if shell.shortcut(ctx, "file.save", "Ctrl+S") {
            self.save(shell, false);
        }
        if ctx.egui_wants_keyboard_input() {
            return;
        }
        if shell.shortcut(ctx, "edit.undo", "Ctrl+Z") {
            self.undo();
        }
        if shell.shortcut(ctx, "edit.delete", "Delete") {
            self.remove();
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

    fn output_picture(&mut self) -> Option<Raster> {
        Some(self.render(self.page, PRINT))
    }

    fn file_chosen(&mut self, tag: &str, path: PathBuf, shell: &mut Shell) {
        let result = match tag {
            "open" => self.open_project(&path),
            "save" => {
                let result = self.save_project(&path);
                return shell.report(result, "Project saved");
            }
            "picture" => self.add_picture(&path),
            "pdf" | "png" => {
                let path = path.with_extension(tag);
                let result = if tag == "pdf" {
                    self.export_pdf()
                        .and_then(|data| std::fs::write(&path, data).map_err(Error::from))
                } else {
                    pixel_media::images::save_png(&self.render(self.page, PRINT), &path)
                };
                if result.is_ok() {
                    shell.exported(&path);
                }
                return shell.report(result, "Copy exported");
            }
            _ => return,
        };
        if let Err(e) = result {
            shell.error(e);
        }
    }

    fn file_dropped(&mut self, path: PathBuf, shell: &mut Shell) {
        match kind_of(&path) {
            MediaKind::Project => self.file_chosen("open", path, shell),
            MediaKind::Image => self.file_chosen("picture", path, shell),
            _ => shell.error(format!("Unsupported file: {}", path.display())),
        }
    }
}

#[cfg(all(target_os = "android", feature = "android-entry"))]
#[no_mangle]
fn android_main(app: pixel_ui::AndroidApp) {
    pixel_ui::run_android(app, App::default, ICON);
}
