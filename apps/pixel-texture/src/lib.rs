//! PIXEL Texture: seamless material textures.

pub mod generate;

use generate::{Blend, Layer, Map, Material, Pattern, PRESETS};
use pixel_core::{AppInfo, Error, Result};
use pixel_media::{kind_of, MediaKind};
use pixel_project::Project;
use pixel_renderer::Raster;
use pixel_ui::{widgets, Dock, PanelSpec, PixelApp, Shell};
use std::path::{Path, PathBuf};

pub const ICON: &[u8] = include_bytes!("../../../shared/icons/pixel-texture.png");
pub const INFO: AppInfo = AppInfo {
    id: "pixel-texture",
    name: "PIXEL Texture",
    tagline: "Seamless textures for games and 3D.",
    accent: [40, 180, 140],
};

const ENTRY: &str = "material.json";
const UNDO: usize = 100;
const PREVIEW: usize = 256;

#[derive(Default)]
pub struct App {
    pub material: Material,
    saved: Material,
    pub map: Map,
    pub tiled: bool,
    pub selected: usize,
    /// Pixels per side of the exported maps.
    pub size: usize,
    project_path: Option<PathBuf>,
    view: Option<(Material, Map, egui::TextureHandle)>,
    undo: Vec<Material>,
    committed: Material,
}

impl App {
    pub fn unsaved(&self) -> bool {
        self.material != self.saved
    }

    fn export_size(&self) -> usize {
        if self.size == 0 {
            1024
        } else {
            self.size
        }
    }

    pub fn use_preset(&mut self, name: &str) {
        self.commit();
        self.material = generate::preset(name);
        self.selected = 0;
    }

    pub fn commit(&mut self) {
        if self.material != self.committed {
            self.undo.push(std::mem::replace(
                &mut self.committed,
                self.material.clone(),
            ));
            if self.undo.len() > UNDO {
                self.undo.remove(0);
            }
        }
    }

    pub fn undo(&mut self) {
        self.commit();
        if let Some(material) = self.undo.pop() {
            self.material = material.clone();
            self.committed = material;
        }
    }

    /// Writes the four maps next to `path`, named after it.
    pub fn export_maps(&self, path: &Path) -> Result<Vec<PathBuf>> {
        let stem = path.file_stem().unwrap_or_default().to_string_lossy();
        Map::ALL
            .iter()
            .map(|&(map, _, suffix)| {
                let file = path.with_file_name(format!("{stem}_{suffix}.png"));
                let image = generate::render(&self.material, map, self.export_size());
                pixel_media::images::save_png(&image, &file)?;
                Ok(file)
            })
            .collect()
    }

    fn project(&self, name: &str) -> Result<Project> {
        let mut project = Project::new(INFO.id, name);
        let json =
            serde_json::to_vec_pretty(&self.material).map_err(|e| Error::msg(e.to_string()))?;
        project.entries.insert(ENTRY.into(), json);
        Ok(project)
    }

    pub fn save_project(&mut self, path: &Path) -> Result<()> {
        let path = path.with_extension("pixel");
        let name = path.file_stem().unwrap_or_default().to_string_lossy();
        let project = self.project(&name)?;
        project.save(&path).map_err(|e| Error::msg(e.to_string()))?;
        self.project_path = Some(path);
        self.saved = self.material.clone();
        Ok(())
    }

    pub fn open_project(&mut self, path: &Path) -> Result<()> {
        let project = Project::load(path).map_err(|e| Error::msg(e.to_string()))?;
        let bytes = project
            .entries
            .get(ENTRY)
            .ok_or_else(|| Error::msg("the project has no material"))?;
        let material: Material = serde_json::from_slice(bytes)
            .map_err(|e| Error::msg(format!("invalid material: {e}")))?;
        *self = Self {
            saved: material.clone(),
            committed: material.clone(),
            material,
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
            _ => shell.save("save", "Save project…", "material.pixel", &["pixel"]),
        }
    }

    fn layers(&mut self, ui: &mut egui::Ui, shell: &mut Shell) {
        ui.label(shell.t("Start from a template"));
        ui.horizontal_wrapped(|ui| {
            for name in PRESETS {
                if ui.button(shell.t(name)).clicked() {
                    self.use_preset(name);
                }
            }
        });
        ui.separator();
        ui.horizontal_wrapped(|ui| {
            if widgets::primary_button(ui, &shell.t("Add layer")).clicked()
                && self.material.layers.len() < 8
            {
                let mut layer = Layer::new(Pattern::Noise, 8);
                layer.amount = 0.5;
                self.material.layers.push(layer);
                self.selected = self.material.layers.len() - 1;
            }
            if ui.button(shell.t("Delete")).clicked() && self.material.layers.len() > 1 {
                let i = self.selected.min(self.material.layers.len() - 1);
                self.material.layers.remove(i);
                self.selected = i.saturating_sub(1);
            }
        });
        for (i, layer) in self.material.layers.iter().enumerate() {
            let name = Pattern::ALL
                .iter()
                .find(|p| p.0 == layer.pattern)
                .map_or("", |p| p.1);
            let label = format!("{}. {}", i + 1, shell.t(name));
            if ui.selectable_label(i == self.selected, label).clicked() {
                self.selected = i;
            }
        }
        let first = self.selected == 0;
        let Some(layer) = self.material.layers.get_mut(self.selected) else {
            return;
        };
        ui.separator();
        ui.horizontal_wrapped(|ui| {
            for (pattern, name) in Pattern::ALL {
                ui.selectable_value(&mut layer.pattern, pattern, shell.t(name));
            }
        });
        let whole = |v: f32| format!("{v:.0}");
        let mut scale = layer.scale as f32;
        widgets::slider(
            ui,
            &shell.t("Repeats"),
            &mut scale,
            1.0..=32.0,
            false,
            whole,
        );
        layer.scale = scale.round() as u32;
        if layer.pattern == Pattern::Noise {
            let mut detail = layer.detail as f32;
            widgets::slider(ui, &shell.t("Detail"), &mut detail, 1.0..=6.0, false, whole);
            layer.detail = detail.round() as u32;
        }
        if !first {
            ui.horizontal_wrapped(|ui| {
                for (blend, name) in Blend::ALL {
                    ui.selectable_value(&mut layer.blend, blend, shell.t(name));
                }
            });
            widgets::slider(
                ui,
                &shell.t("Strength"),
                &mut layer.amount,
                0.0..=1.0,
                false,
                |v| format!("{:.0} %", v * 100.0),
            );
        }
    }

    fn surface(&mut self, ui: &mut egui::Ui, shell: &mut Shell) {
        ui.label(shell.t("Color"));
        ui.horizontal_wrapped(|ui| {
            for color in &mut self.material.colors {
                ui.color_edit_button_srgb(color);
            }
        });
        widgets::slider(
            ui,
            &shell.t("Relief"),
            &mut self.material.relief,
            0.0..=10.0,
            false,
            |v| format!("{v:.1}"),
        );
        let [low, high] = &mut self.material.roughness;
        let percent = |v: f32| format!("{:.0} %", v * 100.0);
        ui.label(shell.t("Roughness"));
        widgets::slider(ui, &shell.t("Low"), low, 0.0..=1.0, false, percent);
        widgets::slider(ui, &shell.t("High"), high, 0.0..=1.0, false, percent);
        let mut seed = self.material.seed;
        ui.horizontal(|ui| {
            ui.label(shell.t("Variation"));
            ui.add(egui::DragValue::new(&mut seed).range(0..=9999));
        });
        self.material.seed = seed;
        ui.separator();
        ui.label(shell.t("Export size"));
        ui.horizontal_wrapped(|ui| {
            let current = self.export_size();
            for size in [512, 1024, 2048] {
                if ui
                    .selectable_label(current == size, format!("{size}"))
                    .clicked()
                {
                    self.size = size;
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
                id: "layers",
                title: "Layers",
                dock: Dock::Left,
                size: 240.0,
            },
            PanelSpec {
                id: "surface",
                title: "Surface",
                dock: Dock::Right,
                size: 230.0,
            },
        ]
    }

    fn panel(&mut self, id: &str, ui: &mut egui::Ui, shell: &mut Shell) {
        match id {
            "layers" => self.layers(ui, shell),
            _ => self.surface(ui, shell),
        }
    }

    fn has_toolbar(&self) -> bool {
        false
    }

    fn workspace(&mut self, ui: &mut egui::Ui, shell: &mut Shell) {
        ui.add_space(12.0);
        ui.vertical_centered(|ui| {
            ui.horizontal_wrapped(|ui| {
                // Centre the row of buttons by hand.
                ui.add_space(((ui.available_width() - 520.0) / 2.0).max(12.0));
                for (map, name, _) in Map::ALL {
                    ui.selectable_value(&mut self.map, map, shell.t(name));
                }
                widgets::switch(ui, &mut self.tiled, shell.t("Tiled"));
            });
            // While a slider is dragged the picture follows every change.
            let stale = self
                .view
                .as_ref()
                .is_none_or(|(m, map, _)| *m != self.material || *map != self.map);
            if stale {
                let image = generate::render(&self.material, self.map, PREVIEW);
                let texture = pixel_ui::media::texture(ui.ctx(), "pixel-texture", &image);
                self.view = Some((self.material.clone(), self.map, texture));
            }
            let Some((_, _, texture)) = &self.view else {
                return;
            };
            let side = (ui.available_width().min(ui.available_height()) - 24.0).max(64.0);
            let (rect, _) = ui.allocate_exact_size(egui::Vec2::splat(side), egui::Sense::hover());
            let times = if self.tiled { 3 } else { 1 };
            let tile = side / times as f32;
            let whole = egui::Rect::from_min_max(egui::Pos2::ZERO, egui::pos2(1.0, 1.0));
            for row in 0..times {
                for column in 0..times {
                    let at = rect.min + egui::vec2(column as f32, row as f32) * tile;
                    let place = egui::Rect::from_min_size(at, egui::Vec2::splat(tile));
                    ui.painter()
                        .image(texture.id(), place, whole, egui::Color32::WHITE);
                }
            }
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
            if ui.button(shell.t("Export maps…")).clicked() {
                shell.save("maps", "Export maps…", "material.png", &["png"]);
                ui.close();
            }
        });
    }

    fn status(&self) -> String {
        let mark = if self.unsaved() { " •" } else { "" };
        let size = self.export_size();
        format!("{size}×{size}{mark}")
    }

    fn update(&mut self, ctx: &egui::Context, shell: &mut Shell) {
        if !ctx.input(|i| i.pointer.any_down()) {
            self.commit();
        }
        if shell.shortcut(ctx, "file.save", "Ctrl+S") {
            self.save(shell, false);
        }
        if shell.shortcut(ctx, "edit.undo", "Ctrl+Z") {
            self.undo();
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
        Some(generate::render(
            &self.material,
            self.map,
            self.export_size(),
        ))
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
            "maps" => {
                let result = self.export_maps(&path);
                if let Ok(files) = &result {
                    files.iter().for_each(|f| shell.exported(f));
                }
                shell.report(result.map(|_| ()), "Copy exported");
            }
            _ => {}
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
