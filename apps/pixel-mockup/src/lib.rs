//! PIXEL UI: interface mock-ups with clickable prototypes.

pub mod design;

use design::{Design, Device, Element, Kind, Screen};
use pixel_core::{AppInfo, Error, Result};
use pixel_media::{kind_of, MediaKind};
use pixel_project::Project;
use pixel_renderer::Raster;
use pixel_ui::{boxes, widgets, Dock, PanelSpec, PixelApp, Shell};
use std::path::{Path, PathBuf};

pub const ICON: &[u8] = include_bytes!("../../../shared/icons/pixel-mockup.png");
pub const INFO: AppInfo = AppInfo {
    id: "pixel-mockup",
    name: "PIXEL UI",
    tagline: "Design app screens and click through them.",
    accent: [125, 90, 240],
};

const ENTRY: &str = "design.json";
const UNDO: usize = 100;
const GRID: f32 = 8.0;
/// Pixels per point of the exported and shown pictures.
const SCALE: f32 = 2.0;

#[derive(Default)]
pub struct App {
    pub design: Design,
    saved: Design,
    pub screen: usize,
    pub selected: Option<usize>,
    /// Pressing components follows their links instead of editing them.
    pub trying: bool,
    pub snap: bool,
    drag: boxes::Drag,
    project_path: Option<PathBuf>,
    view: Option<(Screen, Device, egui::TextureHandle)>,
    undo: Vec<Design>,
    committed: Design,
}

impl App {
    pub fn unsaved(&self) -> bool {
        self.design != self.saved
    }

    fn element(&mut self) -> Option<&mut Element> {
        let index = self.selected?;
        self.design
            .screens
            .get_mut(self.screen)?
            .elements
            .get_mut(index)
    }

    pub fn go(&mut self, screen: usize) {
        self.screen = screen.min(self.design.screens.len() - 1);
        self.selected = None;
    }

    pub fn add(&mut self, kind: Kind, text: &str) {
        let (w, h) = self.design.device.size();
        let elements = &mut self.design.screens[self.screen].elements;
        let offset = (elements.len() % 8) as f32 * 16.0;
        let mut element = Element::new(kind, 0.0, 0.0);
        element.area[0] = (w as f32 - element.area[2]) / 2.0;
        element.area[1] = h as f32 * 0.3 + offset;
        if matches!(kind, Kind::Text | Kind::Button | Kind::Input) {
            element.text = text.into();
        }
        elements.push(element);
        self.selected = Some(elements.len() - 1);
    }

    pub fn duplicate(&mut self) {
        let Some(mut copy) = self.element().map(|e| e.clone()) else {
            return;
        };
        copy.area[0] += 2.0 * GRID;
        copy.area[1] += 2.0 * GRID;
        let elements = &mut self.design.screens[self.screen].elements;
        elements.push(copy);
        self.selected = Some(elements.len() - 1);
    }

    /// Draws the chosen component one place later (in front) or earlier.
    pub fn restack(&mut self, forward: bool) {
        let elements = &mut self.design.screens[self.screen].elements;
        let Some(i) = self.selected.filter(|&i| i < elements.len()) else {
            return;
        };
        let to = if forward { i + 1 } else { i.wrapping_sub(1) };
        if to < elements.len() {
            elements.swap(i, to);
            self.selected = Some(to);
        }
    }

    /// Puts the chosen component in the middle of the screen, side to side.
    pub fn centre(&mut self) {
        let (width, _) = self.design.device.size();
        let elements = &mut self.design.screens[self.screen].elements;
        if let Some(element) = self.selected.and_then(|i| elements.get_mut(i)) {
            element.area[0] = ((width as f32 - element.area[2]) / 2.0).round();
        }
    }

    pub fn remove(&mut self) {
        if let Some(i) = self.selected.take() {
            let elements = &mut self.design.screens[self.screen].elements;
            if i < elements.len() {
                elements.remove(i);
            }
        }
    }

    /// What pressing the component does while trying the prototype.
    pub fn press(&mut self, index: usize) {
        let Some(element) = self.design.screens[self.screen].elements.get_mut(index) else {
            return;
        };
        if matches!(element.kind, Kind::Switch | Kind::Checkbox) {
            element.on = !element.on;
        }
        if let Some(to) = element.link {
            self.go(to);
        }
    }

    pub fn commit(&mut self) {
        if self.design != self.committed {
            self.undo
                .push(std::mem::replace(&mut self.committed, self.design.clone()));
            if self.undo.len() > UNDO {
                self.undo.remove(0);
            }
        }
    }

    pub fn undo(&mut self) {
        self.commit();
        if let Some(design) = self.undo.pop() {
            self.design = design.clone();
            self.committed = design;
            self.go(self.screen);
        }
    }

    fn project(&self, name: &str) -> Result<Project> {
        let mut project = Project::new(INFO.id, name);
        let json =
            serde_json::to_vec_pretty(&self.design).map_err(|e| Error::msg(e.to_string()))?;
        project.entries.insert(ENTRY.into(), json);
        Ok(project)
    }

    pub fn save_project(&mut self, path: &Path) -> Result<()> {
        let path = path.with_extension("pixel");
        let name = path.file_stem().unwrap_or_default().to_string_lossy();
        let project = self.project(&name)?;
        project.save(&path).map_err(|e| Error::msg(e.to_string()))?;
        self.project_path = Some(path);
        self.saved = self.design.clone();
        Ok(())
    }

    pub fn open_project(&mut self, path: &Path) -> Result<()> {
        let project = Project::load(path).map_err(|e| Error::msg(e.to_string()))?;
        let bytes = project
            .entries
            .get(ENTRY)
            .ok_or_else(|| Error::msg("the project has no design"))?;
        let design: Design = serde_json::from_slice(bytes)
            .map_err(|e| Error::msg(format!("invalid design: {e}")))?;
        if design.screens.is_empty() {
            return Err(Error::msg("the design has no screens"));
        }
        *self = Self {
            saved: design.clone(),
            committed: design.clone(),
            design,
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
            _ => shell.save("save", "Save project…", "design.pixel", &["pixel"]),
        }
    }

    fn screens(&mut self, ui: &mut egui::Ui, shell: &mut Shell) {
        widgets::switch(ui, &mut self.trying, shell.t("Try the prototype"));
        ui.separator();
        ui.horizontal_wrapped(|ui| {
            if widgets::primary_button(ui, &shell.t("New screen")).clicked() {
                let name = format!("{} {}", shell.t("Screen"), self.design.screens.len() + 1);
                self.design.screens.push(Screen::blank(&name));
                self.go(self.design.screens.len() - 1);
            }
            if ui.button(shell.t("Duplicate")).clicked() {
                let mut copy = self.design.screens[self.screen].clone();
                copy.name.push_str(" 2");
                // At the end, so no link changes its target.
                self.design.screens.push(copy);
                self.go(self.design.screens.len() - 1);
            }
            if ui.button(shell.t("Delete")).clicked() {
                self.design.remove_screen(self.screen);
                self.go(self.screen);
            }
        });
        for i in 0..self.design.screens.len() {
            if ui
                .selectable_label(i == self.screen, &self.design.screens[i].name)
                .clicked()
            {
                self.go(i);
            }
        }
        ui.add(
            egui::TextEdit::singleline(&mut self.design.screens[self.screen].name)
                .desired_width(f32::INFINITY),
        );
        ui.horizontal(|ui| {
            ui.color_edit_button_srgb(&mut self.design.screens[self.screen].background);
            ui.label(shell.t("Background"));
        });
        ui.separator();
        ui.horizontal_wrapped(|ui| {
            for (device, name) in Device::ALL {
                ui.selectable_value(&mut self.design.device, device, shell.t(name));
            }
        });
        widgets::switch(ui, &mut self.snap, shell.t("Snap to grid"));
    }

    fn components(&mut self, ui: &mut egui::Ui, shell: &mut Shell) {
        ui.horizontal_wrapped(|ui| {
            for (kind, name) in Kind::ALL {
                if ui.button(shell.t(name)).clicked() {
                    let text = shell.t(name);
                    self.add(kind, &text);
                }
            }
        });
        ui.separator();
        let names: Vec<String> = self.design.screens.iter().map(|s| s.name.clone()).collect();
        let Some(element) = self.element() else {
            ui.weak(shell.t("Click a component to edit it."));
            return;
        };
        if matches!(element.kind, Kind::Text | Kind::Button | Kind::Input) {
            ui.add(
                egui::TextEdit::multiline(&mut element.text)
                    .background_color(ui.visuals().widgets.inactive.weak_bg_fill)
                    .desired_rows(2)
                    .desired_width(f32::INFINITY),
            );
            widgets::slider(
                ui,
                &shell.t("Size"),
                &mut element.size,
                10.0..=64.0,
                false,
                |v| format!("{v:.0}"),
            );
        }
        ui.horizontal(|ui| {
            ui.color_edit_button_srgb(&mut element.color);
            ui.label(shell.t("Color"));
        });
        if matches!(
            element.kind,
            Kind::Box | Kind::Button | Kind::Input | Kind::Image
        ) {
            widgets::slider(
                ui,
                &shell.t("Corners"),
                &mut element.radius,
                0.0..=40.0,
                false,
                |v| format!("{v:.0}"),
            );
        }
        if matches!(element.kind, Kind::Switch | Kind::Checkbox) {
            widgets::switch(ui, &mut element.on, shell.t("On"));
        }
        if matches!(element.kind, Kind::Slider | Kind::Progress) {
            widgets::slider(
                ui,
                &shell.t("Value"),
                &mut element.value,
                0.0..=100.0,
                false,
                |v| format!("{v:.0}%"),
            );
        }
        ui.label(shell.t("Opens screen"));
        let none = shell.t("None");
        let current = element.link.and_then(|i| names.get(i)).unwrap_or(&none);
        egui::ComboBox::from_id_salt("link")
            .selected_text(current.clone())
            .show_ui(ui, |ui| {
                ui.selectable_value(&mut element.link, None, &none);
                for (i, name) in names.iter().enumerate() {
                    ui.selectable_value(&mut element.link, Some(i), name);
                }
            });
        ui.horizontal_wrapped(|ui| {
            if ui.button(shell.t("Centre")).clicked() {
                self.centre();
            }
            if ui.button(shell.t("Move up")).clicked() {
                self.restack(true);
            }
            if ui.button(shell.t("Move down")).clicked() {
                self.restack(false);
            }
        });
        ui.horizontal_wrapped(|ui| {
            if ui.button(shell.t("Duplicate")).clicked() {
                self.duplicate();
            }
            if ui.button(shell.t("Delete")).clicked() {
                self.remove();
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
                id: "screens",
                title: "Screens",
                dock: Dock::Left,
                size: 220.0,
            },
            PanelSpec {
                id: "components",
                title: "Components",
                dock: Dock::Right,
                size: 250.0,
            },
        ]
    }

    fn panel(&mut self, id: &str, ui: &mut egui::Ui, shell: &mut Shell) {
        match id {
            "screens" => self.screens(ui, shell),
            _ => self.components(ui, shell),
        }
    }

    fn has_toolbar(&self) -> bool {
        false
    }

    fn workspace(&mut self, ui: &mut egui::Ui, _shell: &mut Shell) {
        let moving = ui.input(|i| i.pointer.is_moving() && i.pointer.any_down());
        let screen = &self.design.screens[self.screen];
        let stale = self
            .view
            .as_ref()
            .is_none_or(|(s, d, _)| s != screen || *d != self.design.device);
        if stale && (!moving || self.view.is_none()) {
            let image = design::render(&self.design, self.screen, SCALE);
            let texture = pixel_ui::media::texture(ui.ctx(), "pixel-mockup", &image);
            let screen = self.design.screens[self.screen].clone();
            self.view = Some((screen, self.design.device, texture));
        }
        let Some((_, _, texture)) = &self.view else {
            return;
        };
        let areas: Vec<[f32; 4]> = self.design.screens[self.screen]
            .elements
            .iter()
            .map(|e| e.area)
            .collect();
        let (w, h) = self.design.device.size();
        let room = ui.available_size() - egui::vec2(24.0, 24.0);
        let selected = self.selected.filter(|_| !self.trying);
        let outcome = ui
            .vertical_centered(|ui| {
                ui.add_space(12.0);
                let size = egui::vec2(w as f32, h as f32);
                boxes::show(ui, texture, size, room, &areas, selected, &mut self.drag)
            })
            .inner;
        if self.trying {
            if let Some(Some(index)) = outcome.picked {
                self.press(index);
            }
            return;
        }
        if let Some(picked) = outcome.picked {
            self.selected = picked;
        }
        let snap = self.snap;
        if let (Some(mut area), Some(element)) = (outcome.moved, self.element()) {
            if snap {
                area = area.map(|v| (v / GRID).round() * GRID);
            }
            element.area = area;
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
            if ui.button(shell.t("Export PNG…")).clicked() {
                shell.save("png", "Export PNG…", "screen.png", &["png"]);
                ui.close();
            }
            if ui.button(shell.t("Export HTML…")).clicked() {
                shell.save("html", "Export HTML…", "prototype.html", &["html"]);
                ui.close();
            }
        });
    }

    fn status(&self) -> String {
        let mark = if self.unsaved() { " •" } else { "" };
        let (w, h) = self.design.device.size();
        format!("{} · {w}×{h}{mark}", self.design.screens[self.screen].name)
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
        Some(design::render(&self.design, self.screen, SCALE))
    }

    fn file_chosen(&mut self, tag: &str, path: PathBuf, shell: &mut Shell) {
        let result = match tag {
            "open" => self.open_project(&path),
            "save" => {
                let result = self.save_project(&path);
                return shell.report(result, "Project saved");
            }
            "png" | "html" => {
                let path = path.with_extension(tag);
                let result = if tag == "png" {
                    let image = design::render(&self.design, self.screen, SCALE);
                    pixel_media::images::save_png(&image, &path)
                } else {
                    let title = path.file_stem().unwrap_or_default().to_string_lossy();
                    std::fs::write(&path, design::html(&self.design, &title)).map_err(Error::from)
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
            _ => shell.error(format!("Unsupported file: {}", path.display())),
        }
    }
}

#[cfg(all(target_os = "android", feature = "android-entry"))]
#[no_mangle]
fn android_main(app: pixel_ui::AndroidApp) {
    pixel_ui::run_android(app, App::default, ICON);
}
