//! PIXEL Slides: presentations with text, pictures and charts.

pub mod deck;

use deck::{Layout, Slide, Theme};
use pixel_core::{AppInfo, Error, Result};
use pixel_media::{kind_of, pdf, MediaKind, IMAGE_EXTENSIONS};
use pixel_project::{AssetRef, Project};
use pixel_renderer::Raster;
use pixel_ui::{widgets, Dock, PanelSpec, PixelApp, Shell};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::Arc;

pub const ICON: &[u8] = include_bytes!("../../../shared/icons/pixel-slides.png");
pub const INFO: AppInfo = AppInfo {
    id: "pixel-slides",
    name: "PIXEL Slides",
    tagline: "Presentations with text, pictures and charts.",
    accent: [250, 160, 60],
};

const ENTRY: &str = "deck.json";
const FOLDER: &str = "pictures/";
const UNDO: usize = 100;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Deck {
    pub theme: Theme,
    pub fade: bool,
    pub slides: Vec<Slide>,
}

impl Default for Deck {
    fn default() -> Self {
        Self {
            theme: Theme::default(),
            fade: true,
            slides: vec![Slide {
                layout: Layout::Title,
                ..Slide::default()
            }],
        }
    }
}

#[derive(Default)]
pub struct App {
    pub deck: Deck,
    saved: Deck,
    /// Picture files by name; they never change once added.
    pub pictures: BTreeMap<String, Arc<[u8]>>,
    decoded: BTreeMap<String, Raster>,
    pub current: usize,
    project_path: Option<PathBuf>,
    /// The slide on screen and what it was drawn from.
    view: Option<(Slide, Theme, usize, egui::TextureHandle)>,
    pub presenting: bool,
    undo: Vec<Deck>,
    committed: Deck,
}

impl App {
    pub fn unsaved(&self) -> bool {
        self.deck != self.saved
    }

    pub fn commit(&mut self) {
        if self.deck != self.committed {
            self.undo
                .push(std::mem::replace(&mut self.committed, self.deck.clone()));
            if self.undo.len() > UNDO {
                self.undo.remove(0);
            }
        }
    }

    pub fn undo(&mut self) {
        self.commit();
        if let Some(deck) = self.undo.pop() {
            self.deck = deck.clone();
            self.committed = deck;
            self.go(self.current);
        }
    }

    pub fn go(&mut self, index: usize) {
        self.current = index.min(self.deck.slides.len() - 1);
    }

    pub fn add(&mut self, duplicate: bool) {
        let slide = if duplicate {
            self.deck.slides[self.current].clone()
        } else {
            Slide::default()
        };
        self.deck.slides.insert(self.current + 1, slide);
        self.current += 1;
    }

    pub fn remove(&mut self) {
        if self.deck.slides.len() > 1 {
            self.deck.slides.remove(self.current);
            self.go(self.current);
        }
    }

    /// Moves the current slide up or down.
    pub fn reorder(&mut self, down: bool) {
        let to = if down {
            (self.current + 1).min(self.deck.slides.len() - 1)
        } else {
            self.current.saturating_sub(1)
        };
        self.deck.slides.swap(self.current, to);
        self.current = to;
    }

    /// Puts a picture file on the current slide.
    pub fn add_picture(&mut self, path: &Path) -> Result<()> {
        if std::fs::metadata(path)?.len() > 64 << 20 {
            return Err(Error::msg("the picture is too large"));
        }
        let bytes = std::fs::read(path)?;
        let image = pixel_media::images::decode(&bytes)?;
        let extension = path
            .extension()
            .map_or_else(|| "img".into(), |e| e.to_string_lossy().to_lowercase());
        // The same content is kept once.
        let name = self
            .pictures
            .iter()
            .find(|(_, v)| ***v == *bytes)
            .map(|(k, _)| k.clone())
            .unwrap_or_else(|| format!("{}.{extension}", self.pictures.len() + 1));
        self.pictures.insert(name.clone(), bytes.into());
        self.decoded.insert(name.clone(), image);
        let slide = &mut self.deck.slides[self.current];
        slide.picture = name;
        slide.layout = Layout::Picture;
        Ok(())
    }

    /// Draws one slide at full size.
    pub fn render(&self, index: usize) -> Raster {
        let slide = &self.deck.slides[index];
        let picture = self.decoded.get(&slide.picture);
        deck::render(slide, self.deck.theme, picture, index + 1)
    }

    pub fn export_pdf(&self) -> Result<Vec<u8>> {
        let pages = (0..self.deck.slides.len())
            .map(|i| {
                let slide = &self.deck.slides[i];
                let picture = self.decoded.get(&slide.picture);
                let (image, text) = deck::draw(slide, self.deck.theme, picture, i + 1);
                Ok(pdf::Page {
                    jpeg: pixel_media::images::encode_jpeg(&image, 90)?,
                    pixels: (deck::WIDTH, deck::HEIGHT),
                    points: (960.0, 540.0),
                    text,
                })
            })
            .collect::<Result<Vec<_>>>()?;
        Ok(pdf::write(&pages))
    }

    fn project(&self, name: &str) -> Result<Project> {
        let mut project = Project::new(INFO.id, name);
        let json = serde_json::to_vec_pretty(&self.deck).map_err(|e| Error::msg(e.to_string()))?;
        project.entries.insert(ENTRY.into(), json);
        for (name, bytes) in &self.pictures {
            if !self.deck.slides.iter().any(|s| &s.picture == name) {
                continue;
            }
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
        self.saved = self.deck.clone();
        Ok(())
    }

    pub fn open_project(&mut self, path: &Path) -> Result<()> {
        let project = Project::load(path).map_err(|e| Error::msg(e.to_string()))?;
        let bytes = project
            .entries
            .get(ENTRY)
            .ok_or_else(|| Error::msg("the project has no slides"))?;
        let deck: Deck = serde_json::from_slice(bytes)
            .map_err(|e| Error::msg(format!("invalid slides: {e}")))?;
        if deck.slides.is_empty() {
            return Err(Error::msg("the project has no slides"));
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
            saved: deck.clone(),
            committed: deck.clone(),
            deck,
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
            _ => shell.save("save", "Save project…", "slides.pixel", &["pixel"]),
        }
    }

    fn list(&mut self, ui: &mut egui::Ui, shell: &mut Shell) {
        ui.horizontal_wrapped(|ui| {
            if widgets::primary_button(ui, &shell.t("New slide")).clicked() {
                self.add(false);
            }
            if ui.button(shell.t("Duplicate")).clicked() {
                self.add(true);
            }
        });
        let mut chosen = None;
        for (i, slide) in self.deck.slides.iter().enumerate() {
            let title = match slide.title.trim() {
                "" => "—",
                title => title,
            };
            let row = egui::Button::selectable(i == self.current, format!("{}. {title}", i + 1))
                .truncate()
                .min_size(egui::vec2(ui.available_width(), 28.0));
            if ui.add(row).clicked() {
                chosen = Some(i);
            }
        }
        if let Some(i) = chosen {
            self.go(i);
        }
        ui.horizontal_wrapped(|ui| {
            if ui.button(shell.t("Move up")).clicked() {
                self.reorder(false);
            }
            if ui.button(shell.t("Move down")).clicked() {
                self.reorder(true);
            }
            if ui.button(shell.t("Delete")).clicked() {
                self.remove();
            }
        });
    }

    fn design(&mut self, ui: &mut egui::Ui, shell: &mut Shell) {
        ui.label(shell.t("Layout"));
        let slide = &mut self.deck.slides[self.current];
        ui.horizontal_wrapped(|ui| {
            for (layout, name) in Layout::ALL {
                ui.selectable_value(&mut slide.layout, layout, shell.t(name));
            }
        });
        if slide.layout == Layout::Picture && ui.button(shell.t("Choose picture…")).clicked() {
            shell.open("picture", "Choose picture…", IMAGE_EXTENSIONS);
        }
        ui.separator();
        ui.label(shell.t("Theme"));
        ui.horizontal_wrapped(|ui| {
            for (theme, name) in Theme::ALL {
                ui.selectable_value(&mut self.deck.theme, theme, shell.t(name));
            }
        });
        widgets::switch(ui, &mut self.deck.fade, shell.t("Fade between slides"));
        ui.separator();
        ui.label(shell.t("Speaker notes"));
        ui.add(
            egui::TextEdit::multiline(&mut self.deck.slides[self.current].notes)
                .background_color(ui.visuals().widgets.inactive.weak_bg_fill)
                .desired_width(f32::INFINITY),
        );
    }

    /// The texture of the current slide, drawn again only when it changes.
    fn picture(&mut self, ctx: &egui::Context) -> egui::TextureHandle {
        let slide = &self.deck.slides[self.current];
        match &self.view {
            Some((s, theme, number, texture))
                if s == slide && *theme == self.deck.theme && *number == self.current =>
            {
                texture.clone()
            }
            _ => {
                let image = self.render(self.current);
                let texture = pixel_ui::media::texture(ctx, "pixel-slides", &image);
                self.view = Some((
                    self.deck.slides[self.current].clone(),
                    self.deck.theme,
                    self.current,
                    texture.clone(),
                ));
                texture
            }
        }
    }

    fn present(&mut self, ctx: &egui::Context, on: bool) {
        self.presenting = on;
        ctx.send_viewport_cmd(egui::ViewportCommand::Fullscreen(on));
    }

    /// The presentation over everything else.
    fn show(&mut self, ctx: &egui::Context) {
        let texture = self.picture(ctx);
        let screen = ctx.content_rect();
        let fade = if self.deck.fade {
            let id = egui::Id::unique(("pixel-slides-fade", self.current));
            ctx.animate_bool_with_time(id, true, 0.35)
        } else {
            1.0
        };
        egui::Area::new(egui::Id::unique("pixel-slides-show"))
            .order(egui::Order::Foreground)
            .fixed_pos(screen.min)
            .show(ctx, |ui| {
                let (rect, response) = ui.allocate_exact_size(screen.size(), egui::Sense::click());
                ui.painter().rect_filled(rect, 0.0, egui::Color32::BLACK);
                let size = texture.resolution_vec2();
                let scale = (rect.width() / size.x).min(rect.height() / size.y);
                let at = egui::Rect::from_center_size(rect.center(), size * scale);
                let uv = egui::Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0));
                ui.painter().image(
                    texture.id(),
                    at,
                    uv,
                    egui::Color32::WHITE.gamma_multiply(fade),
                );
                if response.clicked() {
                    // The left fifth goes back, the rest forward.
                    let back = response
                        .interact_pointer_pos()
                        .is_some_and(|p| p.x < rect.left() + rect.width() / 5.0);
                    if back {
                        self.go(self.current.saturating_sub(1));
                    } else if self.current + 1 == self.deck.slides.len() {
                        self.present(ui.ctx(), false);
                    } else {
                        self.go(self.current + 1);
                    }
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
                id: "slides",
                title: "Slides",
                dock: Dock::Left,
                size: 220.0,
            },
            PanelSpec {
                id: "design",
                title: "Design",
                dock: Dock::Right,
                size: 240.0,
            },
        ]
    }

    fn panel(&mut self, id: &str, ui: &mut egui::Ui, shell: &mut Shell) {
        match id {
            "slides" => self.list(ui, shell),
            _ => self.design(ui, shell),
        }
    }

    fn has_toolbar(&self) -> bool {
        false
    }

    fn workspace(&mut self, ui: &mut egui::Ui, shell: &mut Shell) {
        egui::ScrollArea::vertical()
            .auto_shrink([false, false])
            .show(ui, |ui| {
                let width = (ui.available_width() - 32.0).clamp(160.0, 900.0);
                ui.vertical_centered(|ui| {
                    ui.add_space(10.0);
                    if widgets::primary_button(ui, &shell.t("Present")).clicked() {
                        self.present(ui.ctx(), true);
                    }
                    ui.add_space(8.0);
                    let texture = self.picture(ui.ctx());
                    ui.image((texture.id(), egui::vec2(width, width * 9.0 / 16.0)));
                    ui.add_space(8.0);
                    let slide = &mut self.deck.slides[self.current];
                    let background = ui.visuals().widgets.inactive.weak_bg_fill;
                    ui.add(
                        egui::TextEdit::singleline(&mut slide.title)
                            .hint_text(shell.t("Title"))
                            .background_color(background)
                            .desired_width(width),
                    );
                    let hint = match slide.layout {
                        Layout::Chart => "One “label: number” per line",
                        Layout::Columns => "A line with --- starts the second column",
                        _ => "Text; start a line with - for a bullet",
                    };
                    ui.add(
                        egui::TextEdit::multiline(&mut slide.body)
                            .hint_text(shell.t(hint))
                            .background_color(background)
                            .desired_rows(4)
                            .desired_width(width),
                    );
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
                self.save(shell, true);
                ui.close();
            }
            ui.separator();
            if ui.button(shell.t("Export PDF…")).clicked() {
                shell.save("pdf", "Export PDF…", "slides.pdf", &["pdf"]);
                ui.close();
            }
            if ui.button(shell.t("Export PNG…")).clicked() {
                shell.save("png", "Export PNG…", "slide.png", &["png"]);
                ui.close();
            }
        });
    }

    fn status(&self) -> String {
        let mark = if self.unsaved() { " •" } else { "" };
        format!("{} / {}{mark}", self.current + 1, self.deck.slides.len())
    }

    fn update(&mut self, ctx: &egui::Context, shell: &mut Shell) {
        if self.presenting {
            let pressed = |key| ctx.input(|i| i.key_pressed(key));
            if pressed(egui::Key::Escape) {
                self.present(ctx, false);
                return;
            }
            if pressed(egui::Key::ArrowRight) || pressed(egui::Key::Space) {
                self.go(self.current + 1);
            }
            if pressed(egui::Key::ArrowLeft) {
                self.go(self.current.saturating_sub(1));
            }
            self.show(ctx);
            return;
        }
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
        if shell.shortcut(ctx, "slides.present", "F5") {
            self.present(ctx, true);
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
        Some(self.render(self.current))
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
                        .and_then(|pdf| std::fs::write(&path, pdf).map_err(Error::from))
                } else {
                    pixel_media::images::save_png(&self.render(self.current), &path)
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
