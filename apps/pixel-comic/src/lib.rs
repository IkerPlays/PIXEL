//! PIXEL Comic: pages, panels and speech balloons.

pub mod page;

use page::{Balloon, Kind, Page, HEIGHT, LAYOUTS, WIDTH};
use pixel_core::{AppInfo, Error, Result};
use pixel_media::{kind_of, pdf, MediaKind, IMAGE_EXTENSIONS};
use pixel_project::{AssetRef, Project};
use pixel_renderer::Raster;
use pixel_ui::{boxes, widgets, Dock, PanelSpec, PixelApp, Shell};
use std::collections::BTreeMap;
use std::io::{Cursor, Write};
use std::path::{Path, PathBuf};
use std::sync::Arc;

pub const ICON: &[u8] = include_bytes!("../../../shared/icons/pixel-comic.png");
pub const INFO: AppInfo = AppInfo {
    id: "pixel-comic",
    name: "PIXEL Comic",
    tagline: "Comic pages with panels and speech balloons.",
    accent: [245, 205, 40],
};

const ENTRY: &str = "comic.json";
const FOLDER: &str = "pictures/";
const UNDO: usize = 100;
/// Side of the handle that aims a tail, in page units.
const AIM: f32 = 34.0;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Item {
    Panel(usize),
    Balloon(usize),
}

pub struct App {
    pub pages: Vec<Page>,
    saved: Vec<Page>,
    pub pictures: BTreeMap<String, Arc<[u8]>>,
    decoded: BTreeMap<String, Raster>,
    pub page: usize,
    pub selected: Option<Item>,
    /// The tail of the selected balloon is being dragged.
    aiming: bool,
    drag: boxes::Drag,
    project_path: Option<PathBuf>,
    view: Option<(Page, usize, egui::TextureHandle)>,
    undo: Vec<Vec<Page>>,
    committed: Vec<Page>,
}

fn first_page() -> Vec<Page> {
    vec![Page {
        panels: page::panels(LAYOUTS[3]),
        balloons: Vec::new(),
    }]
}

impl Default for App {
    fn default() -> Self {
        Self {
            pages: first_page(),
            saved: first_page(),
            committed: first_page(),
            pictures: BTreeMap::new(),
            decoded: BTreeMap::new(),
            page: 0,
            selected: None,
            aiming: false,
            drag: boxes::Drag::default(),
            project_path: None,
            view: None,
            undo: Vec::new(),
        }
    }
}

impl App {
    pub fn unsaved(&self) -> bool {
        self.pages != self.saved
    }

    pub fn go(&mut self, index: usize) {
        self.page = index.min(self.pages.len() - 1);
        self.selected = None;
    }

    pub fn add_page(&mut self) {
        let page = Page {
            panels: page::panels(LAYOUTS[3]),
            balloons: Vec::new(),
        };
        self.pages.insert(self.page + 1, page);
        self.go(self.page + 1);
    }

    /// Puts a copy of the current page after it and opens the copy.
    pub fn duplicate_page(&mut self) {
        let page = self.pages[self.page].clone();
        self.pages.insert(self.page + 1, page);
        self.go(self.page + 1);
    }

    /// Moves the current page one place towards the start or the end.
    pub fn move_page(&mut self, later: bool) {
        let to = if later {
            self.page + 1
        } else {
            self.page.wrapping_sub(1)
        };
        if to < self.pages.len() {
            self.pages.swap(self.page, to);
            self.go(to);
        }
    }

    pub fn remove_page(&mut self) {
        if self.pages.len() > 1 {
            self.pages.remove(self.page);
            self.go(self.page);
        }
    }

    /// Replaces the panels, keeping their pictures in order.
    pub fn set_layout(&mut self, rows: &[usize]) {
        let old = &mut self.pages[self.page].panels;
        let mut panels = page::panels(rows);
        for (new, old) in panels.iter_mut().zip(old.iter()) {
            new.picture.clone_from(&old.picture);
        }
        *old = panels;
        self.selected = None;
    }

    pub fn add_balloon(&mut self, kind: Kind, text: String) {
        let balloons = &mut self.pages[self.page].balloons;
        let offset = (balloons.len() % 6) as f32 * 30.0;
        let area = [280.0 + offset, 180.0 + offset, 320.0, 180.0];
        balloons.push(Balloon {
            kind,
            area,
            tail: [area[0] + 80.0, area[1] + 300.0],
            text,
            size: 34.0,
        });
        self.selected = Some(Item::Balloon(balloons.len() - 1));
    }

    pub fn remove(&mut self) {
        let page = &mut self.pages[self.page];
        match self.selected.take() {
            Some(Item::Panel(i)) if i < page.panels.len() => {
                page.panels.remove(i);
            }
            Some(Item::Balloon(i)) if i < page.balloons.len() => {
                page.balloons.remove(i);
            }
            _ => {}
        }
    }

    /// Puts a picture file in the selected panel, or in the first empty one.
    pub fn add_picture(&mut self, path: &Path) -> Result<()> {
        if std::fs::metadata(path)?.len() > 64 << 20 {
            return Err(Error::msg("the picture is too large"));
        }
        let panels = &self.pages[self.page].panels;
        let target = match self.selected {
            Some(Item::Panel(i)) if i < panels.len() => i,
            _ => panels
                .iter()
                .position(|p| p.picture.is_empty())
                .ok_or_else(|| Error::msg("select a panel for the picture"))?,
        };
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
        self.pages[self.page].panels[target].picture = name;
        self.selected = Some(Item::Panel(target));
        self.view = None;
        Ok(())
    }

    pub fn commit(&mut self) {
        if self.pages != self.committed {
            self.undo
                .push(std::mem::replace(&mut self.committed, self.pages.clone()));
            if self.undo.len() > UNDO {
                self.undo.remove(0);
            }
        }
    }

    pub fn undo(&mut self) {
        self.commit();
        if let Some(pages) = self.undo.pop() {
            self.pages = pages.clone();
            self.committed = pages;
            self.go(self.page);
        }
    }

    pub fn render(&self, index: usize) -> Raster {
        page::render(&self.pages[index], &self.decoded)
    }

    pub fn export_pdf(&self) -> Result<Vec<u8>> {
        let pages = (0..self.pages.len())
            .map(|i| {
                Ok(pdf::Page {
                    jpeg: pixel_media::images::encode_jpeg(&self.render(i), 90)?,
                    pixels: (WIDTH, HEIGHT),
                    points: (480.0, 720.0),
                    text: page::text_lines(&self.pages[i], 720.0),
                })
            })
            .collect::<Result<Vec<_>>>()?;
        Ok(pdf::write(&pages))
    }

    /// A comic book archive: the pages as numbered pictures in a ZIP.
    pub fn export_cbz(&self) -> Result<Vec<u8>> {
        let fail = |e: zip::result::ZipError| Error::msg(e.to_string());
        let mut zip = zip::ZipWriter::new(Cursor::new(Vec::new()));
        // PNG is already compressed.
        let options = zip::write::SimpleFileOptions::default()
            .compression_method(zip::CompressionMethod::Stored);
        for i in 0..self.pages.len() {
            zip.start_file(format!("page-{:03}.png", i + 1), options)
                .map_err(fail)?;
            zip.write_all(&pixel_media::images::encode_png(&self.render(i))?)?;
        }
        Ok(zip.finish().map_err(fail)?.into_inner())
    }

    fn project(&self, name: &str) -> Result<Project> {
        let mut project = Project::new(INFO.id, name);
        let json = serde_json::to_vec_pretty(&self.pages).map_err(|e| Error::msg(e.to_string()))?;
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
        self.saved = self.pages.clone();
        Ok(())
    }

    pub fn open_project(&mut self, path: &Path) -> Result<()> {
        let project = Project::load(path).map_err(|e| Error::msg(e.to_string()))?;
        let bytes = project
            .entries
            .get(ENTRY)
            .ok_or_else(|| Error::msg("the project has no comic"))?;
        let pages: Vec<Page> =
            serde_json::from_slice(bytes).map_err(|e| Error::msg(format!("invalid comic: {e}")))?;
        if pages.is_empty() {
            return Err(Error::msg("the comic has no pages"));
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
            saved: pages.clone(),
            committed: pages.clone(),
            pages,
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
            _ => shell.save("save", "Save project…", "comic.pixel", &["pixel"]),
        }
    }

    fn page_list(&mut self, ui: &mut egui::Ui, shell: &mut Shell) {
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
            for i in 0..self.pages.len() {
                if ui
                    .selectable_label(i == self.page, format!(" {} ", i + 1))
                    .clicked()
                {
                    self.go(i);
                }
            }
        });
        ui.separator();
        ui.label(shell.t("Panel layout"));
        ui.horizontal_wrapped(|ui| {
            for rows in LAYOUTS {
                let name: Vec<String> = rows.iter().map(usize::to_string).collect();
                if ui.button(name.join("+")).clicked() {
                    self.set_layout(rows);
                }
            }
        });
    }

    fn properties(&mut self, ui: &mut egui::Ui, shell: &mut Shell) {
        ui.label(shell.t("Add balloon"));
        ui.horizontal_wrapped(|ui| {
            for (kind, name) in Kind::ALL {
                if ui.button(shell.t(name)).clicked() {
                    let text = shell.t("Text");
                    self.add_balloon(kind, text);
                }
            }
        });
        ui.separator();
        if ui.button(shell.t("Choose picture…")).clicked() {
            shell.open("picture", "Choose picture…", IMAGE_EXTENSIONS);
        }
        let page = &mut self.pages[self.page];
        match self.selected {
            Some(Item::Panel(i)) => {
                let Some(panel) = page.panels.get_mut(i) else {
                    return;
                };
                widgets::slider(
                    ui,
                    &shell.t("Zoom"),
                    &mut panel.zoom,
                    1.0..=4.0,
                    false,
                    |v| format!("{v:.1}×"),
                );
                let percent = |v: f32| format!("{:+.0}", v * 100.0);
                widgets::slider(ui, "X", &mut panel.focus[0], -1.0..=1.0, false, percent);
                widgets::slider(ui, "Y", &mut panel.focus[1], -1.0..=1.0, false, percent);
            }
            Some(Item::Balloon(i)) => {
                let Some(balloon) = page.balloons.get_mut(i) else {
                    return;
                };
                ui.horizontal_wrapped(|ui| {
                    for (kind, name) in Kind::ALL {
                        ui.selectable_value(&mut balloon.kind, kind, shell.t(name));
                    }
                });
                ui.add(
                    egui::TextEdit::multiline(&mut balloon.text)
                        .background_color(ui.visuals().widgets.inactive.weak_bg_fill)
                        .desired_width(f32::INFINITY),
                );
                widgets::slider(
                    ui,
                    &shell.t("Size"),
                    &mut balloon.size,
                    16.0..=96.0,
                    false,
                    |v| format!("{v:.0}"),
                );
                if balloon.kind != Kind::Caption {
                    ui.weak(shell.t("Drag the dot to aim the tail."));
                }
            }
            None => {
                ui.weak(shell.t("Click a panel or balloon to edit it."));
                return;
            }
        }
        if ui.button(shell.t("Delete")).clicked() {
            self.remove();
        }
    }

    fn canvas(&mut self, ui: &mut egui::Ui) {
        let moving = ui.input(|i| i.pointer.is_moving() && i.pointer.any_down());
        let current = &self.pages[self.page];
        let stale = self
            .view
            .as_ref()
            .is_none_or(|(p, n, _)| p != current || *n != self.page);
        let missing = self.view.as_ref().is_none_or(|v| v.1 != self.page);
        if missing || (stale && !moving) {
            let image = self.render(self.page);
            let texture = pixel_ui::media::texture(ui.ctx(), "pixel-comic", &image);
            self.view = Some((self.pages[self.page].clone(), self.page, texture));
        }
        let Some((_, _, texture)) = &self.view else {
            return;
        };
        let page = &self.pages[self.page];
        let panels = page.panels.len();
        let mut areas: Vec<[f32; 4]> = page.panels.iter().map(|p| p.area).collect();
        areas.extend(page.balloons.iter().map(|b| b.area));
        let tail = match self.selected {
            Some(Item::Balloon(i)) => page
                .balloons
                .get(i)
                .filter(|b| b.kind != Kind::Caption)
                .map(|b| [b.tail[0] - AIM / 2.0, b.tail[1] - AIM / 2.0, AIM, AIM]),
            _ => None,
        };
        let tail_index = tail.map(|t| {
            areas.push(t);
            areas.len() - 1
        });
        self.drag.bare = tail_index;
        let selected = if self.aiming {
            tail_index
        } else {
            self.selected.map(|item| match item {
                Item::Panel(i) => i,
                Item::Balloon(i) => panels + i,
            })
        };
        let room = ui.available_size() - egui::vec2(24.0, 24.0);
        let outcome = ui
            .vertical_centered(|ui| {
                ui.add_space(12.0);
                let size = egui::vec2(WIDTH as f32, HEIGHT as f32);
                boxes::show(ui, texture, size, room, &areas, selected, &mut self.drag)
            })
            .inner;
        // The dot that aims the tail.
        if let Some(t) = tail {
            let scale = outcome.page.width() / WIDTH as f32;
            let centre = egui::vec2(t[0] + AIM / 2.0, t[1] + AIM / 2.0);
            let at = outcome.page.min + centre * scale;
            let accent = ui.visuals().selection.stroke.color;
            ui.painter().circle(
                at,
                7.0,
                accent,
                egui::Stroke::new(2.0, egui::Color32::BLACK),
            );
        }
        if let Some(picked) = outcome.picked {
            self.aiming = picked.is_some() && picked == tail_index;
            if !self.aiming {
                self.selected = picked.map(|i| {
                    if i < panels {
                        Item::Panel(i)
                    } else {
                        Item::Balloon(i - panels)
                    }
                });
            }
        }
        let Some(area) = outcome.moved else {
            return;
        };
        let page = &mut self.pages[self.page];
        match self.selected {
            Some(Item::Balloon(i)) if self.aiming => {
                if let Some(b) = page.balloons.get_mut(i) {
                    b.tail = [area[0] + area[2] / 2.0, area[1] + area[3] / 2.0];
                }
            }
            Some(Item::Balloon(i)) => {
                if let Some(b) = page.balloons.get_mut(i) {
                    // The tail travels with its balloon.
                    b.tail = [
                        b.tail[0] + area[0] - b.area[0],
                        b.tail[1] + area[1] - b.area[1],
                    ];
                    b.area = area;
                }
            }
            Some(Item::Panel(i)) => {
                if let Some(p) = page.panels.get_mut(i) {
                    p.area = area;
                }
            }
            None => {}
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
                id: "item",
                title: "Balloons",
                dock: Dock::Right,
                size: 250.0,
            },
        ]
    }

    fn panel(&mut self, id: &str, ui: &mut egui::Ui, shell: &mut Shell) {
        match id {
            "pages" => self.page_list(ui, shell),
            _ => self.properties(ui, shell),
        }
    }

    fn has_toolbar(&self) -> bool {
        false
    }

    fn workspace(&mut self, ui: &mut egui::Ui, _shell: &mut Shell) {
        self.canvas(ui);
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
            for (tag, title, name) in [
                ("pdf", "Export PDF…", "comic.pdf"),
                ("cbz", "Export CBZ…", "comic.cbz"),
                ("png", "Export PNG…", "page.png"),
                ("txt", "Export script…", "script.txt"),
            ] {
                if ui.button(shell.t(title)).clicked() {
                    shell.save(tag, title, name, &[]);
                    ui.close();
                }
            }
        });
    }

    fn status(&self) -> String {
        let mark = if self.unsaved() { " •" } else { "" };
        format!("{} / {}{mark}", self.page + 1, self.pages.len())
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
        Some(self.render(self.page))
    }

    fn file_chosen(&mut self, tag: &str, path: PathBuf, shell: &mut Shell) {
        let result = match tag {
            "open" => self.open_project(&path),
            "save" => {
                let result = self.save_project(&path);
                return shell.report(result, "Project saved");
            }
            "picture" => self.add_picture(&path),
            "pdf" | "cbz" | "png" | "txt" => {
                let path = path.with_extension(tag);
                let data = match tag {
                    "pdf" => self.export_pdf(),
                    "cbz" => self.export_cbz(),
                    "png" => pixel_media::images::encode_png(&self.render(self.page)),
                    _ => Ok(page::script(&self.pages).into_bytes()),
                };
                let result = data.and_then(|data| std::fs::write(&path, data).map_err(Error::from));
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
