//! PIXEL Motion: keyframe animation.

pub mod export;
pub mod render;
pub mod scene;
mod timeline;

use pixel_core::{timecode, AppInfo, Error, Result};
use pixel_media::{ffmpeg, kind_of, MediaKind};
use pixel_project::{AssetRef, Project};
use pixel_ui::icons::{icon_button, Icon};
use pixel_ui::jobs::Job;
use pixel_ui::{widgets, Dock, PanelSpec, PixelApp, Shell};
use render::Cache;
use scene::{Easing, Kind, Layer, Preset, Property, Scene};
use std::path::{Path, PathBuf};

pub const ICON: &[u8] = include_bytes!("../../../shared/icons/pixel-motion.png");
pub const INFO: AppInfo = AppInfo {
    id: "pixel-motion",
    name: "PIXEL Motion",
    tagline: "Animation and motion graphics.",
    accent: [180, 110, 255],
};

/// Widest preview rendered; larger windows scale it up.
const PREVIEW: u32 = 960;
const UNDO_LIMIT: usize = 100;
const PALETTE: [[u8; 3]; 5] = [
    [255, 107, 74],
    [47, 208, 138],
    [90, 140, 255],
    [255, 194, 61],
    [180, 110, 255],
];

pub struct App {
    pub scene: Scene,
    pub selected: Option<usize>,
    pub time: f32,
    playing: bool,
    cache: Cache,
    rows: timeline::Rows,
    /// The preview and what it shows.
    preview: Option<(Scene, u32, u32, egui::TextureHandle)>,
    /// The scene as of the last undo step.
    committed: Scene,
    undo: Vec<Scene>,
    redo: Vec<Scene>,
    saved: Scene,
    project_path: Option<PathBuf>,
    exporting: Option<Job<Result<PathBuf>>>,
    /// Offset between the pointer and the centre of the layer being dragged.
    grab: Option<(f32, f32)>,
}

impl Default for App {
    fn default() -> Self {
        Self::with_scene(Scene::default())
    }
}

impl App {
    fn with_scene(scene: Scene) -> Self {
        Self {
            committed: scene.clone(),
            saved: scene.clone(),
            scene,
            selected: None,
            time: 0.0,
            playing: false,
            cache: Cache::default(),
            rows: timeline::Rows::default(),
            preview: None,
            undo: Vec::new(),
            redo: Vec::new(),
            project_path: None,
            exporting: None,
            grab: None,
        }
    }

    pub fn busy(&self) -> bool {
        self.exporting.is_some()
    }

    pub fn unsaved(&self) -> bool {
        self.scene != self.saved
    }

    /// Makes what changed since the last call one undo step.
    pub fn commit(&mut self) {
        if self.scene != self.committed {
            self.undo
                .push(std::mem::replace(&mut self.committed, self.scene.clone()));
            if self.undo.len() > UNDO_LIMIT {
                self.undo.remove(0);
            }
            self.redo.clear();
        }
    }

    fn step(&mut self, forward: bool) {
        self.commit();
        let (from, to) = if forward {
            (&mut self.redo, &mut self.undo)
        } else {
            (&mut self.undo, &mut self.redo)
        };
        if let Some(previous) = from.pop() {
            to.push(std::mem::replace(&mut self.scene, previous));
            self.committed = self.scene.clone();
            self.selected = self.selected.filter(|&i| i < self.scene.layers.len());
        }
    }

    pub fn undo(&mut self) {
        self.step(false);
    }

    pub fn redo(&mut self) {
        self.step(true);
    }

    pub fn add(&mut self, kind: Kind) {
        let n = self.scene.layers.len();
        let (name, color) = match &kind {
            Kind::Rectangle { .. } => ("Rectangle", PALETTE[n % PALETTE.len()]),
            Kind::Ellipse { .. } => ("Ellipse", PALETTE[n % PALETTE.len()]),
            Kind::Text { .. } => ("Text", [255, 255, 255]),
            Kind::Image { .. } => ("Image", [255, 255, 255]),
            Kind::Polygon { inner, .. } if *inner < 0.999 => ("Star", PALETTE[n % PALETTE.len()]),
            Kind::Polygon { .. } => ("Polygon", PALETTE[n % PALETTE.len()]),
        };
        let (x, y) = (
            self.scene.width as f32 / 2.0,
            self.scene.height as f32 / 2.0,
        );
        self.scene
            .layers
            .push(Layer::new(format!("{name} {}", n + 1), kind, color, x, y));
        self.scene.number();
        self.selected = Some(n);
    }

    pub fn delete(&mut self) {
        if let Some(i) = self.selected.take() {
            if i < self.scene.layers.len() {
                // Whoever followed it stays where it was.
                let id = self.scene.layers[i].id;
                for child in 0..self.scene.layers.len() {
                    if self.scene.layers[child].parent == Some(id) {
                        self.scene.set_parent(child, None, self.time);
                    }
                }
                self.scene.layers.remove(i);
            }
        }
    }

    pub fn duplicate(&mut self) {
        if let Some(layer) = self.selected.and_then(|i| self.scene.layers.get(i)) {
            let mut copy = layer.clone();
            copy.name.push_str(" copy");
            copy.id = 0;
            self.scene.layers.push(copy);
            self.scene.number();
            self.selected = Some(self.scene.layers.len() - 1);
        }
    }

    fn move_layer(&mut self, up: bool) {
        let Some(i) = self.selected else { return };
        let other = if up { i + 1 } else { i.wrapping_sub(1) };
        if other < self.scene.layers.len() {
            self.scene.layers.swap(i, other);
            self.selected = Some(other);
        }
    }

    pub fn toggle_play(&mut self) {
        self.playing = !self.playing;
        if self.playing && self.time >= self.scene.duration - 0.01 {
            self.time = 0.0;
        }
    }

    /// What saving under `name` would write.
    fn project(&self, name: &str) -> Result<Project> {
        let mut project = Project::new(INFO.id, name);
        project.manifest.assets = self
            .scene
            .layers
            .iter()
            .filter_map(|l| match &l.kind {
                Kind::Image { path } => Some(AssetRef {
                    name: l.name.clone(),
                    path: path.to_string_lossy().into_owned(),
                    kind: MediaKind::Image.label().into(),
                    external: true,
                }),
                _ => None,
            })
            .collect();
        let json = serde_json::to_vec_pretty(&self.scene).map_err(|e| Error::msg(e.to_string()))?;
        project.entries.insert("scene.json".into(), json);
        Ok(project)
    }

    pub fn save_project(&mut self, path: &Path) -> Result<()> {
        let path = path.with_extension("pixel");
        let name = path.file_stem().unwrap_or_default().to_string_lossy();
        let project = self.project(&name)?;
        project.save(&path).map_err(|e| Error::msg(e.to_string()))?;
        self.project_path = Some(path);
        self.saved = self.scene.clone();
        Ok(())
    }

    pub fn open_project(&mut self, path: &Path) -> Result<()> {
        let project = Project::load(path).map_err(|e| Error::msg(e.to_string()))?;
        let bytes = project
            .entries
            .get("scene.json")
            .ok_or_else(|| Error::msg("the project has no animation"))?;
        let mut scene: Scene = serde_json::from_slice(bytes)
            .map_err(|e| Error::msg(format!("invalid animation: {e}")))?;
        if !scene.valid() {
            return Err(Error::msg("the animation has invalid values"));
        }
        scene.number();
        *self = Self::with_scene(scene);
        self.project_path = Some(path.to_path_buf());
        Ok(())
    }

    fn save(&mut self, shell: &mut Shell, ask: bool) {
        match self.project_path.clone() {
            Some(path) if !ask => {
                let result = self.save_project(&path);
                shell.report(result, "Project saved");
            }
            _ => shell.save("save", "Save project…", "animation.pixel", &["pixel"]),
        }
    }

    fn export_buttons(&mut self, ui: &mut egui::Ui, shell: &mut Shell) {
        if self.busy() {
            ui.horizontal(|ui| {
                ui.spinner();
                ui.label(shell.t("Exporting…"));
            });
            return;
        }
        if let Some(sound) = &self.scene.sound {
            let name = sound.file_name().unwrap_or_default().to_string_lossy();
            ui.add(egui::Label::new(format!("♪ {name}")).truncate());
            if ui.button(shell.t("Remove sound")).clicked() {
                self.scene.sound = None;
            }
        } else if ui
            .button(shell.t("Add sound…"))
            .on_hover_text(shell.t("Heard in the exported MP4."))
            .clicked()
        {
            shell.open("sound", "Add sound…", pixel_media::AUDIO_EXTENSIONS);
        }
        ui.horizontal_wrapped(|ui| {
            let formats: [(&str, &str, &str, &[&str]); 3] = [
                ("gif", "GIF", "animation.gif", &["gif"]),
                ("mp4", "MP4", "animation.mp4", &["mp4"]),
                ("png", "PNG", "frame.png", &["png"]),
            ];
            for (tag, label, name, extensions) in formats {
                if ui.button(label).clicked() {
                    shell.save(tag, "Export", name, extensions);
                }
            }
        });
    }

    fn layers_panel(&mut self, ui: &mut egui::Ui, shell: &mut Shell) {
        ui.horizontal_wrapped(|ui| {
            if ui.button(shell.t("Rectangle")).clicked() {
                self.add(Kind::Rectangle {
                    width: 320.0,
                    height: 200.0,
                    radius: 24.0,
                });
            }
            if ui.button(shell.t("Ellipse")).clicked() {
                self.add(Kind::Ellipse {
                    width: 220.0,
                    height: 220.0,
                });
            }
            for (label, sides, inner) in [("Star", 5, 0.45), ("Polygon", 6, 1.0)] {
                if ui.button(shell.t(label)).clicked() {
                    self.add(Kind::Polygon {
                        size: 260.0,
                        sides,
                        inner,
                    });
                }
            }
            if ui.button(shell.t("Text")).clicked() {
                self.add(Kind::Text {
                    text: "PIXEL".into(),
                    size: 120.0,
                });
            }
            if ui.button(shell.t("Image…")).clicked() {
                shell.open(
                    "image",
                    "Import image…",
                    &["png", "jpg", "jpeg", "webp", "bmp", "gif"],
                );
            }
        });
        ui.separator();
        for i in (0..self.scene.layers.len()).rev() {
            ui.horizontal(|ui| {
                let layer = &mut self.scene.layers[i];
                let eye = if layer.visible {
                    Icon::Eye
                } else {
                    Icon::EyeOff
                };
                if icon_button(ui, eye, &shell.t("Visibility"), false).clicked() {
                    layer.visible = !layer.visible;
                }
                if ui
                    .selectable_label(self.selected == Some(i), layer.name.as_str())
                    .clicked()
                {
                    self.selected = Some(i);
                }
            });
        }
        if self.selected.is_some() {
            ui.horizontal(|ui| {
                if icon_button(ui, Icon::Up, &shell.t("Move up"), false).clicked() {
                    self.move_layer(true);
                }
                if icon_button(ui, Icon::Down, &shell.t("Move down"), false).clicked() {
                    self.move_layer(false);
                }
                if icon_button(ui, Icon::Copy, &shell.t("Duplicate"), false).clicked() {
                    self.duplicate();
                }
                if icon_button(ui, Icon::Trash, &shell.t("Delete"), false).clicked() {
                    self.delete();
                }
            });
        }
    }

    fn layer_properties(&mut self, ui: &mut egui::Ui, shell: &Shell, index: usize) {
        let (width, height) = (self.scene.width as f32, self.scene.height as f32);
        let time = self.time;
        let layer = &mut self.scene.layers[index];
        ui.add(egui::TextEdit::singleline(&mut layer.name).desired_width(f32::INFINITY));
        let pixels = |v: f32| format!("{v:.0} px");
        match &mut layer.kind {
            Kind::Rectangle {
                width,
                height,
                radius,
            } => {
                widgets::slider(ui, &shell.t("Width"), width, 2.0..=2000.0, true, pixels);
                widgets::slider(ui, &shell.t("Height"), height, 2.0..=2000.0, true, pixels);
                widgets::slider(ui, &shell.t("Corners"), radius, 0.0..=300.0, false, pixels);
            }
            Kind::Ellipse { width, height } => {
                widgets::slider(ui, &shell.t("Width"), width, 2.0..=2000.0, true, pixels);
                widgets::slider(ui, &shell.t("Height"), height, 2.0..=2000.0, true, pixels);
            }
            Kind::Text { text, size } => {
                ui.add(egui::TextEdit::multiline(text).desired_rows(2));
                widgets::slider(ui, &shell.t("Size"), size, 8.0..=500.0, true, pixels);
            }
            Kind::Image { .. } => {}
            Kind::Polygon { size, sides, inner } => {
                widgets::slider(ui, &shell.t("Size"), size, 4.0..=2000.0, true, pixels);
                let mut count = *sides as f32;
                widgets::slider(ui, &shell.t("Sides"), &mut count, 3.0..=16.0, false, |v| {
                    format!("{v:.0}")
                });
                *sides = count.round() as u32;
                widgets::slider(ui, &shell.t("Pointiness"), inner, 0.15..=1.0, false, |v| {
                    format!("{:.0}%", (1.0 - v) * 100.0)
                });
            }
        }
        if !matches!(layer.kind, Kind::Image { .. }) {
            widgets::color_picker(ui, &mut layer.color);
        }
        ui.separator();
        widgets::title(ui, &shell.t("Animation"));
        ui.horizontal_wrapped(|ui| {
            for preset in Preset::ALL {
                if ui.button(shell.t(preset.label())).clicked() {
                    layer.apply(preset, time, 0.8);
                }
            }
        });
        for property in Property::ALL {
            let range = match property {
                Property::X => -width..=2.0 * width,
                Property::Y => -height..=2.0 * height,
                Property::Scale => 0.0..=5.0,
                Property::Rotation => -360.0..=360.0,
                Property::Opacity => 0.0..=1.0,
            };
            let channel = layer.channel_mut(property);
            let here = channel.key_near(time);
            ui.horizontal(|ui| {
                let icon = if here.is_some() {
                    Icon::KeyFilled
                } else {
                    Icon::Key
                };
                if icon_button(ui, icon, &shell.t("Keyframe"), false).clicked() {
                    channel.toggle_key(time);
                }
                ui.vertical(|ui| {
                    let mut value = channel.at(time);
                    let before = value;
                    widgets::slider(
                        ui,
                        &shell.t(property.label()),
                        &mut value,
                        range,
                        false,
                        |v| match property {
                            Property::Scale | Property::Opacity => format!("{:.0}%", v * 100.0),
                            Property::Rotation => format!("{v:.0}°"),
                            _ => format!("{v:.0}"),
                        },
                    );
                    if value != before {
                        channel.set(time, value);
                    }
                });
            });
            if let Some(i) = channel.key_near(time) {
                ui.horizontal_wrapped(|ui| {
                    for easing in Easing::ALL {
                        let selected = channel.keys[i].easing == easing;
                        let name = shell.t(match easing {
                            Easing::Linear => "Linear",
                            Easing::Smooth => "Smooth",
                            Easing::Out => "Ease out",
                            Easing::Back => "Bounce",
                            Easing::Hold => "Hold",
                        });
                        if ui.selectable_label(selected, name).clicked() {
                            channel.keys[i].easing = easing;
                        }
                    }
                });
            }
        }
    }

    /// Which layer it follows and where it turns around.
    fn rig_section(&mut self, ui: &mut egui::Ui, shell: &Shell, index: usize) {
        widgets::title(ui, &shell.t("Rig"));
        let current = self.scene.layers[index]
            .parent
            .and_then(|id| self.scene.index_of(id));
        let none = shell.t("Nothing");
        let mut choice = current;
        egui::ComboBox::from_label(shell.t("Follows"))
            .selected_text(current.map_or(none.clone(), |i| self.scene.layers[i].name.clone()))
            .show_ui(ui, |ui| {
                ui.selectable_value(&mut choice, None, none);
                for (i, layer) in self.scene.layers.iter().enumerate() {
                    if !self.scene.follows(i, index) {
                        ui.selectable_value(&mut choice, Some(i), layer.name.as_str());
                    }
                }
            });
        if choice != current {
            self.scene.set_parent(index, choice, self.time);
        }
        let (w, h) = self.cache.size(&self.scene.layers[index]);
        ui.label(shell.t("Pivot"));
        ui.horizontal_wrapped(|ui| {
            for (label, pivot) in [
                ("Centre", [0.0, 0.0]),
                ("Top", [0.0, -h / 2.0]),
                ("Bottom", [0.0, h / 2.0]),
                ("Left", [-w / 2.0, 0.0]),
                ("Right", [w / 2.0, 0.0]),
            ] {
                let selected = self.scene.layers[index].pivot == pivot;
                if ui.selectable_label(selected, shell.t(label)).clicked() {
                    self.scene.set_pivot(index, pivot, self.time);
                }
            }
        });
    }

    fn properties_panel(&mut self, ui: &mut egui::Ui, shell: &mut Shell) {
        if let Some(index) = self.selected.filter(|&i| i < self.scene.layers.len()) {
            self.layer_properties(ui, shell, index);
            ui.separator();
            self.rig_section(ui, shell, index);
            ui.separator();
        }
        widgets::title(ui, &shell.t("Scene"));
        widgets::slider(
            ui,
            &shell.t("Duration"),
            &mut self.scene.duration,
            1.0..=60.0,
            true,
            |v| format!("{v:.1} s"),
        );
        if ui.button(shell.t("Reverse animation")).clicked() {
            let duration = self.scene.duration;
            for layer in &mut self.scene.layers {
                layer.channels.iter_mut().for_each(|c| c.reverse(duration));
            }
        }
        ui.horizontal_wrapped(|ui| {
            for (w, h, label) in [
                (1280, 720, "16:9"),
                (1080, 1080, "1:1"),
                (720, 1280, "9:16"),
            ] {
                let selected = (self.scene.width, self.scene.height) == (w, h);
                if ui.selectable_label(selected, label).clicked() {
                    (self.scene.width, self.scene.height) = (w, h);
                }
            }
        });
        ui.label(shell.t("Background"));
        widgets::color_picker(ui, &mut self.scene.background);
        ui.separator();
        widgets::title(ui, &shell.t("Export"));
        self.export_buttons(ui, shell);
    }

    fn viewport(&mut self, ui: &mut egui::Ui) {
        let height = (ui.available_height() * 0.64).max(160.0);
        let (area, response) = ui.allocate_exact_size(
            egui::vec2(ui.available_width(), height),
            egui::Sense::click_and_drag(),
        );
        let ratio = self.scene.width as f32 / self.scene.height as f32;
        let width = (area.width() - 24.0).min((area.height() - 12.0) * ratio);
        let screen = egui::Rect::from_center_size(area.center(), egui::vec2(width, width / ratio));
        let zoom = width / self.scene.width as f32;

        let pointer = response.interact_pointer_pos().map(|p| {
            let at = (p - screen.min) / zoom;
            (at.x, at.y)
        });
        if let Some((x, y)) = pointer {
            if response.drag_started() || response.clicked() {
                // The press position, not where the pointer is once it counts as a drag.
                let origin = ui.input(|i| i.pointer.press_origin()).map_or((x, y), |p| {
                    let at = (p - screen.min) / zoom;
                    (at.x, at.y)
                });
                let time = self.time;
                let cache = &mut self.cache;
                let scene = &self.scene;
                self.selected = (0..scene.layers.len())
                    .rev()
                    .find(|&i| render::hit(cache, scene, i, time, origin.0, origin.1));
                self.grab = self.selected.filter(|_| response.drag_started()).map(|i| {
                    let at = self.scene.placement(i, time);
                    (at.x - origin.0, at.y - origin.1)
                });
            }
            if let (Some((dx, dy)), Some(i), true) = (self.grab, self.selected, response.dragged())
            {
                // The position is stored relative to the parent.
                let parent = self.scene.parent_placement(i, self.time);
                let (px, py) = parent.undo(x + dx - parent.x, y + dy - parent.y);
                let layer = &mut self.scene.layers[i];
                layer.channel_mut(Property::X).set(self.time, px);
                layer.channel_mut(Property::Y).set(self.time, py);
            }
        }
        if response.drag_stopped() {
            self.grab = None;
        }

        let pixels = (width * ui.ctx().pixels_per_point()).clamp(16.0, PREVIEW as f32) as u32;
        let time = self.time.to_bits();
        let fresh = self
            .preview
            .as_ref()
            .is_some_and(|(s, t, w, _)| *s == self.scene && *t == time && *w == pixels);
        if !fresh {
            let picture = render::frame(&self.scene, &mut self.cache, self.time, pixels);
            let image = egui::ColorImage::from_rgba_unmultiplied(
                [picture.width, picture.height],
                &picture.pixels,
            );
            let options = egui::TextureOptions::LINEAR;
            let texture = match self.preview.take() {
                Some((.., mut texture)) => {
                    texture.set(image, options);
                    texture
                }
                None => ui.ctx().load_texture("motion", image, options),
            };
            self.preview = Some((self.scene.clone(), time, pixels, texture));
        }
        if let Some((.., texture)) = &self.preview {
            egui::Image::new(texture)
                .corner_radius(10)
                .paint_at(ui, screen);
        }
        if let Some(index) = self.selected.filter(|&i| i < self.scene.layers.len()) {
            let (w, h) = self.cache.size(&self.scene.layers[index]);
            let at = self.scene.placement(index, self.time);
            let scale = at.scale * zoom;
            let (cx, cy) = self.scene.centre(index, self.time);
            let centre = screen.min + egui::vec2(cx, cy) * zoom;
            let turn = egui::emath::Rot2::from_angle(at.degrees.to_radians());
            ui.painter().with_clip_rect(area).circle_filled(
                screen.min + egui::vec2(at.x, at.y) * zoom,
                4.0,
                ui.visuals().selection.stroke.color,
            );
            let corners = [(-1.0, -1.0), (1.0, -1.0), (1.0, 1.0), (-1.0, 1.0)]
                .map(|(x, y)| centre + turn * egui::vec2(x * w, y * h) * (scale / 2.0));
            let accent = ui.visuals().selection.stroke.color;
            ui.painter()
                .with_clip_rect(area)
                .add(egui::Shape::closed_line(
                    corners.to_vec(),
                    egui::Stroke::new(1.5, accent),
                ));
        }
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
            panel("layers", "Layers", Dock::Left, 220.0),
            panel("properties", "Properties", Dock::Right, 260.0),
        ]
    }

    fn panel(&mut self, id: &str, ui: &mut egui::Ui, shell: &mut Shell) {
        match id {
            "layers" => self.layers_panel(ui, shell),
            _ => self.properties_panel(ui, shell),
        }
    }

    fn workspace(&mut self, ui: &mut egui::Ui, _shell: &mut Shell) {
        // Room for the floating toolbar.
        ui.add_space(64.0);
        self.viewport(ui);
        ui.add_space(6.0);
        self.rows
            .show(ui, &mut self.scene, &mut self.selected, &mut self.time);
    }

    fn toolbar(&mut self, ui: &mut egui::Ui, shell: &mut Shell) {
        let (icon, label) = if self.playing {
            (Icon::Pause, "Pause")
        } else {
            (Icon::Play, "Play")
        };
        if icon_button(ui, icon, &shell.t(label), self.playing).clicked() {
            self.toggle_play();
        }
        if icon_button(ui, Icon::Stop, &shell.t("Stop"), false).clicked() {
            self.playing = false;
            self.time = 0.0;
        }
        ui.add_sized(
            [58.0, 20.0],
            egui::Label::new(timecode(f64::from(self.time))),
        );
        ui.separator();
        ui.add_enabled_ui(!self.undo.is_empty(), |ui| {
            if icon_button(ui, Icon::Undo, &shell.t("Undo"), false).clicked() {
                self.undo();
            }
        });
        ui.add_enabled_ui(!self.redo.is_empty(), |ui| {
            if icon_button(ui, Icon::Redo, &shell.t("Redo"), false).clicked() {
                self.redo();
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
            self.export_buttons(ui, shell);
        });
    }

    fn status(&self) -> String {
        let name = self
            .project_path
            .as_ref()
            .and_then(|p| p.file_name())
            .map_or_else(|| "untitled".into(), |n| n.to_string_lossy().into_owned());
        let mark = if self.unsaved() { " •" } else { "" };
        format!(
            "{name}{mark}  |  {}×{}",
            self.scene.width, self.scene.height
        )
    }

    fn update(&mut self, ctx: &egui::Context, shell: &mut Shell) {
        if self.playing {
            self.time += ctx.input(|i| i.stable_dt).min(0.1);
            // Loops, as the GIF will.
            if self.time >= self.scene.duration {
                self.time = 0.0;
            }
            ctx.request_repaint();
        }
        self.time = self.time.min(self.scene.duration);
        if let Some(outcome) = self.exporting.as_ref().and_then(Job::poll) {
            self.exporting = None;
            match outcome {
                Some(Ok(path)) => {
                    shell.exported(&path);
                    shell.info(shell.t("Animation exported"));
                }
                Some(Err(e)) => shell.error(e),
                None => shell.error("the export stopped unexpectedly"),
            }
        }
        if self.busy() {
            ctx.request_repaint_after(std::time::Duration::from_millis(100));
        }
        // A drag or a sentence being typed becomes one undo step when it ends.
        if !ctx.input(|i| i.pointer.any_down()) && !ctx.egui_wants_keyboard_input() {
            self.commit();
        }
        if shell.shortcut(ctx, "transport.play", "Space") {
            self.toggle_play();
        }
        if shell.shortcut(ctx, "edit.delete", "Delete") {
            self.delete();
        }
        if shell.shortcut(ctx, "edit.redo", "Ctrl+Shift+Z") {
            self.redo();
        }
        if shell.shortcut(ctx, "edit.undo", "Ctrl+Z") {
            self.undo();
        }
        if shell.shortcut(ctx, "file.save", "Ctrl+S") {
            self.save(shell, false);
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
        let width = self.scene.width;
        Some(render::frame(
            &self.scene,
            &mut render::Cache::default(),
            self.time,
            width,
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
            "image" => self.file_dropped(path, shell),
            "sound" => self.scene.sound = Some(path),
            "gif" | "mp4" | "png" if !self.busy() => {
                if tag == "mp4" && !ffmpeg::available() {
                    shell.error(shell.t("MP4 export needs FFmpeg; export a GIF instead."));
                    return;
                }
                let (scene, time, tag) = (self.scene.clone(), self.time, tag.to_owned());
                self.exporting = Some(Job::spawn(move || match tag.as_str() {
                    "gif" => export::gif(&scene, &path),
                    "mp4" => export::mp4(&scene, &path),
                    _ => export::png(&scene, time, &path),
                }));
            }
            _ => {}
        }
    }

    fn file_dropped(&mut self, path: PathBuf, shell: &mut Shell) {
        match kind_of(&path) {
            MediaKind::Project => self.file_chosen("open", path, shell),
            MediaKind::Image => match pixel_media::images::dimensions(&path) {
                Ok((width, _)) => {
                    self.add(Kind::Image { path });
                    // Large pictures start fitted to the scene.
                    let fit = (self.scene.width as f32 * 0.7 / width as f32).min(1.0);
                    if let Some(layer) = self.scene.layers.last_mut() {
                        layer.channel_mut(Property::Scale).value = fit;
                    }
                }
                Err(e) => shell.error(e),
            },
            _ => shell.error(format!("Unsupported file: {}", path.display())),
        }
    }
}

#[cfg(all(target_os = "android", feature = "android-entry"))]
#[no_mangle]
fn android_main(app: pixel_ui::AndroidApp) {
    pixel_ui::run_android(app, App::default, ICON);
}
