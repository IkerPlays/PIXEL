//! PIXEL 3D: a small 3D modeller.

pub mod export;
pub mod formats;
pub mod math;
pub mod mesh;
pub mod render;
pub mod rig;
pub mod scene;
mod timeline;

use math::{add, scale, sub, unrotate, Vec3};
use mesh::Primitive;
use pixel_core::{AppInfo, Error, Result};
use pixel_media::{images, kind_of, MediaKind};
use pixel_project::Project;
use pixel_ui::icons::{icon_button, tool_group, Icon};
use pixel_ui::jobs::Job;
use pixel_ui::{widgets, Dock, PanelSpec, PixelApp, Shell};
use render::{Options, Picks};
use scene::{Camera, Object, Scene};
use std::path::{Path, PathBuf};

pub const ICON: &[u8] = include_bytes!("../../../shared/icons/pixel-3d.png");
pub const INFO: AppInfo = AppInfo {
    id: "pixel-3d",
    name: "PIXEL 3D",
    tagline: "3D modelling and rendering.",
    accent: [56, 196, 224],
};

/// Widest picture drawn in the editor; larger windows scale it up.
const VIEW_LIMIT: f32 = 1100.0;
const UNDO_LIMIT: usize = 60;
/// Largest OBJ file that is read.
const OBJ_LIMIT: u64 = 32 << 20;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Tool {
    Orbit,
    Move,
    Rotate,
    Scale,
}

const TOOLS: [Tool; 4] = [Tool::Orbit, Tool::Move, Tool::Rotate, Tool::Scale];

/// The editor's picture and what it was drawn from.
struct View {
    scene: Scene,
    camera: Camera,
    size: (usize, usize),
    marks: (Option<usize>, Option<usize>, bool),
    moment: (u32, bool, Option<usize>),
    picks: Picks,
    texture: egui::TextureHandle,
}

pub struct App {
    pub scene: Scene,
    pub camera: Camera,
    pub tool: Tool,
    pub selected: Option<usize>,
    pub face_mode: bool,
    /// Copies the "Repeat" buttons make, the original included.
    pub copies: usize,
    pub face: Option<usize>,
    /// Posing the skeleton instead of the whole object.
    pub bone_mode: bool,
    pub bone: Option<usize>,
    /// Moment of the animation being shown.
    pub time: f32,
    playing: bool,
    /// Where the view is gliding to.
    fly: Option<Vec3>,
    view: Option<View>,
    /// The scene as of the last undo step.
    committed: Scene,
    undo: Vec<Scene>,
    redo: Vec<Scene>,
    saved: Scene,
    project_path: Option<PathBuf>,
    rendering: Option<Job<Result<PathBuf>>>,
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
            selected: (!scene.objects.is_empty()).then_some(0),
            scene,
            camera: Camera::default(),
            tool: Tool::Orbit,
            face_mode: false,
            copies: 3,
            face: None,
            bone_mode: false,
            bone: None,
            time: 0.0,
            playing: false,
            fly: None,
            view: None,
            undo: Vec::new(),
            redo: Vec::new(),
            project_path: None,
            rendering: None,
        }
    }

    pub fn busy(&self) -> bool {
        self.rendering.is_some()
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
            self.selected = self.selected.filter(|&i| i < self.scene.objects.len());
            self.face = None;
        }
    }

    pub fn undo(&mut self) {
        self.step(false);
    }

    pub fn redo(&mut self) {
        self.step(true);
    }

    fn select(&mut self, object: Option<usize>, face: Option<usize>) {
        if self.selected != object {
            self.bone = None;
        }
        self.selected = object;
        self.face = face.filter(|_| self.face_mode);
    }

    fn object(&mut self) -> Option<&mut Object> {
        self.selected.and_then(|i| self.scene.objects.get_mut(i))
    }

    pub fn add(&mut self, primitive: Primitive) {
        let n = self.scene.objects.len();
        let mut object = Object::new(format!("{} {}", primitive.label(), n + 1), primitive.mesh());
        object.smooth = matches!(primitive, Primitive::Sphere | Primitive::Torus);
        object.position = self.camera.target;
        // Beside what is already there, not inside it.
        while self.scene.objects.iter().any(|o| {
            math::sub(o.position, object.position)
                .iter()
                .all(|d| d.abs() < 1.0)
        }) {
            object.position[0] += 2.5;
        }
        self.scene.objects.push(object);
        self.select(Some(n), None);
    }

    pub fn delete(&mut self) {
        if let Some(face) = self.face.take() {
            if let Some(o) = self.object() {
                o.mesh.delete_face(face);
            }
        } else if let Some(i) = self.selected.take() {
            if i < self.scene.objects.len() {
                self.scene.objects.remove(i);
            }
        }
    }

    pub fn duplicate(&mut self) {
        if let Some(object) = self.selected.and_then(|i| self.scene.objects.get(i)) {
            let mut copy = object.clone();
            copy.name.push_str(" copy");
            copy.position[0] += 0.5;
            copy.position[2] += 0.5;
            self.scene.objects.push(copy);
            self.select(Some(self.scene.objects.len() - 1), None);
        }
    }

    /// Adds the reflection of the selected object on the other side of X = 0.
    pub fn mirror_copy(&mut self) {
        if let Some(object) = self.selected.and_then(|i| self.scene.objects.get(i)) {
            let copy = object.mirrored();
            self.scene.objects.push(copy);
            self.select(Some(self.scene.objects.len() - 1), None);
        }
    }

    pub fn extrude(&mut self) {
        if let (Some(face), Some(o)) = (self.face, self.object()) {
            o.mesh.extrude(face, 0.5);
        }
    }

    pub fn inset(&mut self) {
        if let (Some(face), Some(o)) = (self.face, self.object()) {
            o.mesh.inset(face, 0.3);
        }
    }

    pub fn subdivide(&mut self) {
        self.face = None;
        if let Some(o) = self.object() {
            o.mesh.subdivide();
        }
    }

    /// Repeats the selected mesh in a row along `axis`.
    pub fn repeat(&mut self, axis: usize) {
        self.face = None;
        let count = self.copies;
        if let Some(o) = self.object() {
            o.mesh.repeat(axis, count);
        }
    }

    /// Centres the view on the selected object.
    pub fn focus(&mut self) {
        let time = self.time;
        self.fly = self.object().map(|o| o.pose_at(time).position);
    }

    /// Moves the selected face, or the whole object, by a world space offset.
    pub fn translate(&mut self, offset: Vec3) {
        let (face, time) = (self.face, self.time);
        let Some(o) = self.object() else { return };
        match face.and_then(|f| o.mesh.faces.get(f).cloned()) {
            Some(corners) => {
                let local = unrotate(offset, o.rotation);
                let local = [0, 1, 2].map(|i| {
                    if o.scale[i].abs() < 1e-4 {
                        0.0
                    } else {
                        local[i] / o.scale[i]
                    }
                });
                let mut moved: Vec<u32> = corners;
                moved.sort_unstable();
                moved.dedup();
                for i in moved {
                    if let Some(v) = o.mesh.vertices.get_mut(i as usize) {
                        *v = add(*v, local);
                    }
                }
            }
            None => {
                let mut pose = o.pose_at(time);
                pose.position = add(pose.position, offset);
                o.set_pose(time, pose);
            }
        }
    }

    /// What a drag of `delta` points does with the current tool.
    fn drag(&mut self, delta: egui::Vec2, height: f32) {
        match self.tool {
            Tool::Orbit => {
                self.camera.yaw = (self.camera.yaw - delta.x * 0.4) % 360.0;
                self.camera.pitch = (self.camera.pitch + delta.y * 0.4).clamp(-89.0, 89.0);
            }
            Tool::Move => {
                let [right, up, _] = self.camera.axes();
                let unit = self.camera.pixel(height);
                let offset = sub(scale(right, delta.x * unit), scale(up, delta.y * unit));
                self.translate(offset);
            }
            Tool::Rotate => {
                let (time, bone) = (self.time, self.bone.filter(|_| self.bone_mode));
                // A bone turns in the plane the camera roughly faces.
                let front = self.camera.yaw.to_radians().cos();
                if let Some(o) = self.object() {
                    let mut pose = o.pose_at(time);
                    match bone.and_then(|b| pose.bones.get_mut(b)) {
                        Some(turn) => {
                            turn[2] -= delta.x * 0.6 * front.signum();
                            turn[0] += delta.y * 0.6 * front.signum();
                        }
                        None => {
                            pose.rotation[1] += delta.x * 0.6;
                            pose.rotation[0] += delta.y * 0.6;
                        }
                    }
                    o.set_pose(time, pose);
                }
            }
            Tool::Scale => {
                let time = self.time;
                if let Some(o) = self.object() {
                    let factor = ((delta.x - delta.y) * 0.008).exp();
                    let mut pose = o.pose_at(time);
                    pose.scale = pose.scale.map(|s| (s * factor).clamp(0.01, 100.0));
                    o.set_pose(time, pose);
                }
            }
        }
    }

    fn pan(&mut self, delta: egui::Vec2, height: f32) {
        let [right, up, _] = self.camera.axes();
        let unit = self.camera.pixel(height);
        let offset = sub(scale(up, delta.y * unit), scale(right, delta.x * unit));
        self.camera.target = add(self.camera.target, offset);
    }

    fn zoom(&mut self, factor: f32) {
        self.camera.distance = (self.camera.distance / factor).clamp(0.3, 200.0);
    }

    /// What saving under `name` would write.
    fn project(&self, name: &str) -> Result<Project> {
        let mut project = Project::new(INFO.id, name);
        let json = serde_json::to_vec(&self.scene).map_err(|e| Error::msg(e.to_string()))?;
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
            .ok_or_else(|| Error::msg("the project has no scene"))?;
        let scene: Scene =
            serde_json::from_slice(bytes).map_err(|e| Error::msg(format!("invalid scene: {e}")))?;
        if !scene.valid() {
            return Err(Error::msg("the scene has invalid geometry"));
        }
        *self = Self::with_scene(scene);
        self.project_path = Some(path.to_path_buf());
        Ok(())
    }

    fn import_obj(&mut self, path: &Path) -> Result<()> {
        if std::fs::metadata(path)?.len() > OBJ_LIMIT {
            return Err(Error::msg("the model file is too large"));
        }
        let objects = formats::from_obj(&std::fs::read_to_string(path)?)?;
        self.scene.objects.extend(objects);
        self.select(Some(self.scene.objects.len() - 1), None);
        Ok(())
    }

    fn save(&mut self, shell: &mut Shell, ask: bool) {
        match self.project_path.clone() {
            Some(path) if !ask => {
                let result = self.save_project(&path);
                shell.report(result, "Project saved");
            }
            _ => shell.save("save", "Save project…", "model.pixel", &["pixel"]),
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
        ui.horizontal_wrapped(|ui| {
            if widgets::primary_button(ui, &shell.t("Render image…")).clicked() {
                shell.save("render", "Render image…", "render.png", &["png"]);
            }
            if ui.button("OBJ").clicked() {
                shell.save("obj", "Export", "model.obj", &["obj"]);
            }
            if ui.button("STL").clicked() {
                shell.save("stl", "Export", "model.stl", &["stl"]);
            }
        });
    }

    fn objects_panel(&mut self, ui: &mut egui::Ui, shell: &mut Shell) {
        ui.horizontal_wrapped(|ui| {
            for primitive in Primitive::ALL {
                if ui.button(shell.t(primitive.label())).clicked() {
                    self.add(primitive);
                }
            }
            if ui.button(shell.t("Import OBJ…")).clicked() {
                shell.open("import", "Import OBJ…", &["obj"]);
            }
        });
        ui.separator();
        for i in 0..self.scene.objects.len() {
            ui.horizontal(|ui| {
                let object = &mut self.scene.objects[i];
                let eye = if object.visible {
                    Icon::Eye
                } else {
                    Icon::EyeOff
                };
                if icon_button(ui, eye, &shell.t("Visibility"), false).clicked() {
                    object.visible = !object.visible;
                }
                if ui
                    .selectable_label(self.selected == Some(i), object.name.as_str())
                    .clicked()
                {
                    self.select(Some(i), None);
                }
            });
        }
        if self.selected.is_some() {
            ui.horizontal(|ui| {
                if icon_button(ui, Icon::Copy, &shell.t("Duplicate"), false).clicked() {
                    self.duplicate();
                }
                if icon_button(ui, Icon::Trash, &shell.t("Delete"), false).clicked() {
                    self.delete();
                }
            });
        }
    }

    fn properties_panel(&mut self, ui: &mut egui::Ui, shell: &mut Shell) {
        let face = self.face;
        if self.selected.is_some() {
            if self.face_mode {
                widgets::title(ui, &shell.t("Face"));
                if face.is_none() {
                    ui.weak(shell.t("Click a face to select it."));
                }
                ui.add_enabled_ui(face.is_some(), |ui| {
                    ui.horizontal_wrapped(|ui| {
                        if ui.button(shell.t("Extrude")).clicked() {
                            self.extrude();
                        }
                        if ui.button(shell.t("Inset")).clicked() {
                            self.inset();
                        }
                        if ui.button(shell.t("Delete face")).clicked() {
                            self.delete();
                        }
                    });
                });
                ui.separator();
            }
            if ui.button(shell.t("Subdivide")).clicked() {
                self.subdivide();
            }
            if ui.button(shell.t("Mirror copy")).clicked() {
                self.mirror_copy();
            }
            ui.horizontal(|ui| {
                ui.label(shell.t("Repeat"));
                ui.add(egui::DragValue::new(&mut self.copies).range(2..=20));
                for (axis, name) in ["X", "Y", "Z"].into_iter().enumerate() {
                    if ui.button(name).clicked() {
                        self.repeat(axis);
                    }
                }
            });
        }
        let time = self.time;
        if let Some(o) = self.object() {
            ui.add(egui::TextEdit::singleline(&mut o.name).desired_width(f32::INFINITY));
            let mut pose = o.pose_at(time);
            let before = pose.clone();
            ui.label(shell.t("Position"));
            drag_row(ui, &mut pose.position, 0.05, -20.0..=20.0);
            ui.label(shell.t("Rotation"));
            drag_row(ui, &mut pose.rotation, 1.0, -720.0..=720.0);
            ui.label(shell.t("Scale"));
            drag_row(ui, &mut pose.scale, 0.05, 0.05..=10.0);
            if pose != before {
                o.set_pose(time, pose);
            }
            pixel_ui::widgets::switch(ui, &mut o.smooth, shell.t("Smooth shading"));
            widgets::color_picker(ui, &mut o.color);
            ui.separator();
        }
        self.rig_section(ui, shell);
        ui.separator();
        self.animation_section(ui, shell);
        ui.separator();
        widgets::title(ui, &shell.t("Light"));
        let degrees = |v: f32| format!("{v:.0}°");
        let scene = &mut self.scene;
        widgets::slider(
            ui,
            &shell.t("Direction"),
            &mut scene.light_turn,
            -180.0..=180.0,
            false,
            degrees,
        );
        widgets::slider(
            ui,
            &shell.t("Height"),
            &mut scene.light_height,
            0.0..=90.0,
            false,
            degrees,
        );
        ui.label(shell.t("Background"));
        widgets::color_picker(ui, &mut scene.background);
        ui.separator();
        widgets::title(ui, &shell.t("Export"));
        self.export_buttons(ui, shell);
    }

    /// The bone whose projection is closest to a point of the viewport.
    fn bone_near(&self, at: egui::Vec2, size: egui::Vec2) -> Option<usize> {
        let object = self.scene.objects.get(self.selected?)?;
        let screen =
            |p| render::on_screen(&self.camera, size.x, size.y, p).map(|[x, y]| egui::vec2(x, y));
        render::bone_lines(object, self.time)
            .into_iter()
            .enumerate()
            .filter_map(|(i, (head, tail))| {
                let (a, b) = (screen(head)?, screen(tail)?);
                let along = b - a;
                let t = ((at - a).dot(along) / along.length_sq().max(1e-3)).clamp(0.0, 1.0);
                Some(((at - a - along * t).length(), i))
            })
            .filter(|(d, _)| *d < 22.0)
            .min_by(|a, b| a.0.total_cmp(&b.0))
            .map(|(_, i)| i)
    }

    pub fn toggle_play(&mut self) {
        self.playing = !self.playing;
        if self.playing && self.time >= self.scene.duration - 0.01 {
            self.time = 0.0;
        }
    }

    pub fn toggle_key(&mut self) {
        let time = self.time;
        if let Some(o) = self.object() {
            o.toggle_key(time);
        }
    }

    fn animation_bar(&mut self, ui: &mut egui::Ui, shell: &mut Shell) {
        ui.horizontal_centered(|ui| {
            let (icon, label) = if self.playing {
                (Icon::Pause, "Pause")
            } else {
                (Icon::Play, "Play")
            };
            if icon_button(ui, icon, &shell.t(label), self.playing).clicked() {
                self.toggle_play();
            }
            let here = self
                .selected
                .and_then(|i| self.scene.objects.get(i))
                .is_some_and(|o| o.key_near(self.time).is_some());
            let icon = if here { Icon::KeyFilled } else { Icon::Key };
            ui.add_enabled_ui(self.selected.is_some(), |ui| {
                if icon_button(ui, icon, &shell.t("Keyframe"), false).clicked() {
                    self.toggle_key();
                }
            });
            let object = self.selected.and_then(|i| self.scene.objects.get(i));
            if timeline::show(ui, &mut self.time, self.scene.duration, object) {
                self.playing = false;
            }
        });
    }

    fn rig_section(&mut self, ui: &mut egui::Ui, shell: &mut Shell) {
        widgets::title(ui, &shell.t("Skeleton"));
        let (bone, time) = (self.bone, self.time);
        let mut choose = None;
        let Some(o) = self.object() else { return };
        ui.horizontal_wrapped(|ui| {
            for count in [2, 3, 5] {
                if ui.button(format!("{} {count}", shell.t("Spine"))).clicked() {
                    o.add_spine(count);
                    choose = Some(Some(0));
                }
            }
            if ui.button(shell.t("Add bone")).clicked() {
                if let Some(new) = o.add_bone(bone) {
                    choose = Some(Some(new));
                }
            }
            if !o.bones.is_empty() && ui.button(shell.t("Remove bones")).clicked() {
                o.remove_bones();
                choose = Some(None);
            }
        });
        ui.horizontal_wrapped(|ui| {
            for (i, b) in o.bones.iter().enumerate() {
                if ui.selectable_label(bone == Some(i), &b.name).clicked() {
                    choose = Some(Some(i));
                }
            }
        });
        if let Some(i) = bone.filter(|&i| i < o.bones.len()) {
            let mut pose = o.pose_at(time);
            let before = pose.clone();
            ui.label(shell.t("Bone rotation"));
            drag_row(ui, &mut pose.bones[i], 1.0, -180.0..=180.0);
            if pose != before {
                o.set_pose(time, pose);
            }
            ui.label(shell.t("Bone start"));
            drag_row(ui, &mut o.bones[i].head, 0.05, -20.0..=20.0);
            ui.label(shell.t("Bone end"));
            drag_row(ui, &mut o.bones[i].tail, 0.05, -20.0..=20.0);
        }
        if !o.bones.is_empty() && ui.button(shell.t("Reset pose")).clicked() {
            let mut pose = o.pose_at(time);
            pose.bones.iter_mut().for_each(|r| *r = [0.0; 3]);
            o.set_pose(time, pose);
        }
        if let Some(new) = choose {
            self.bone = new;
            self.bone_mode = new.is_some();
        }
    }

    fn animation_section(&mut self, ui: &mut egui::Ui, shell: &mut Shell) {
        widgets::title(ui, &shell.t("Animation"));
        widgets::slider(
            ui,
            &shell.t("Duration"),
            &mut self.scene.duration,
            1.0..=30.0,
            false,
            |v| format!("{v:.1} s"),
        );
        let duration = self.scene.duration;
        let mut start = false;
        if let Some(o) = self.object() {
            ui.horizontal_wrapped(|ui| {
                if ui.button(shell.t("Turntable")).clicked() {
                    o.turntable(duration);
                    start = true;
                }
                if !o.keys.is_empty() && ui.button(shell.t("Clear animation")).clicked() {
                    let pose = o.pose_at(0.0);
                    o.keys.clear();
                    o.set_pose(0.0, pose);
                }
            });
        }
        if start {
            self.time = 0.0;
            self.playing = true;
        }
        if !self.busy() {
            ui.horizontal_wrapped(|ui| {
                if ui.button("GIF").clicked() {
                    shell.save("gif", "Export", "animation.gif", &["gif"]);
                }
                if ui.button("MP4").clicked() {
                    shell.save("mp4", "Export", "animation.mp4", &["mp4"]);
                }
            });
        }
    }

    fn viewport(&mut self, ui: &mut egui::Ui) {
        let area = ui.available_rect_before_wrap();
        let response = ui.allocate_rect(area, egui::Sense::click_and_drag());
        let height = area.height();
        let touches = ui.input(|i| i.multi_touch());
        match touches {
            Some(t) => {
                // Two fingers move and zoom the view, whatever the tool.
                self.pan(t.translation_delta, height);
                self.zoom(t.zoom_delta);
            }
            None => {
                if response.hovered() {
                    let (zoom, scroll) = ui.input(|i| (i.zoom_delta(), i.smooth_scroll_delta().y));
                    self.zoom(zoom * (scroll * 0.0025).exp());
                }
                if response.dragged_by(egui::PointerButton::Primary) {
                    self.drag(response.drag_delta(), height);
                } else if response.dragged() {
                    self.pan(response.drag_delta(), height);
                }
            }
        }

        let ratio = (VIEW_LIMIT / (area.width() * ui.ctx().pixels_per_point())).min(1.0)
            * ui.ctx().pixels_per_point();
        let size = (
            (area.width() * ratio).max(16.0) as usize,
            (area.height() * ratio).max(16.0) as usize,
        );
        let marks = (self.selected, self.face, self.face_mode);
        let moment = (self.time.to_bits(), self.bone_mode, self.bone);
        let fresh = self.view.as_ref().is_some_and(|v| {
            v.size == size
                && v.camera == self.camera
                && v.marks == marks
                && v.moment == moment
                && v.scene == self.scene
        });
        if !fresh {
            let options = Options {
                grid: true,
                selected: self.selected,
                face: self.face,
                edges: self.face_mode,
                time: self.time,
                bones: self.bone_mode,
                bone: self.bone,
            };
            let (picture, picks) =
                render::render(&self.scene, &self.camera, size.0, size.1, options);
            let image = egui::ColorImage::from_rgba_unmultiplied(
                [picture.width, picture.height],
                &picture.pixels,
            );
            let filter = egui::TextureOptions::LINEAR;
            let texture = match self.view.take() {
                Some(mut v) => {
                    v.texture.set(image, filter);
                    v.texture
                }
                None => ui.ctx().load_texture("viewport", image, filter),
            };
            self.view = Some(View {
                scene: self.scene.clone(),
                camera: self.camera,
                size: (picture.width, picture.height),
                marks,
                moment,
                picks,
                texture,
            });
        }
        let Some(view) = &self.view else { return };
        egui::Image::new(&view.texture).paint_at(ui, area);
        if response.clicked() && self.bone_mode {
            if let Some(p) = response.interact_pointer_pos() {
                if let Some(bone) = self.bone_near(p - area.min, area.size()) {
                    self.bone = Some(bone);
                    ui.ctx().request_repaint();
                    return;
                }
            }
        }
        let Some(view) = &self.view else { return };
        if response.clicked() {
            if let Some(p) = response.interact_pointer_pos() {
                let at = (p - area.min) / area.size();
                let x = ((at.x * view.size.0 as f32) as usize).min(view.size.0 - 1);
                let y = ((at.y * view.size.1 as f32) as usize).min(view.size.1 - 1);
                let pick = view.picks.get(y * view.size.0 + x).copied().flatten();
                self.select(pick.map(|p| p.0 as usize), pick.map(|p| p.1 as usize));
                ui.ctx().request_repaint();
            }
        }
    }
}

/// Three numbers in a row.
fn drag_row(
    ui: &mut egui::Ui,
    values: &mut Vec3,
    speed: f32,
    range: std::ops::RangeInclusive<f32>,
) {
    ui.horizontal(|ui| {
        for (value, axis) in values.iter_mut().zip(["X ", "Y ", "Z "]) {
            ui.add(
                egui::DragValue::new(value)
                    .speed(speed)
                    .range(range.clone())
                    .max_decimals(2)
                    .prefix(axis),
            );
        }
    });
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
            panel("objects", "Objects", Dock::Left, 210.0),
            panel("properties", "Properties", Dock::Right, 260.0),
        ]
    }

    fn panel(&mut self, id: &str, ui: &mut egui::Ui, shell: &mut Shell) {
        match id {
            "objects" => self.objects_panel(ui, shell),
            _ => self.properties_panel(ui, shell),
        }
    }

    fn workspace(&mut self, ui: &mut egui::Ui, shell: &mut Shell) {
        let area = ui.available_rect_before_wrap();
        let split = area.bottom() - timeline::HEIGHT;
        let top = egui::Rect::from_min_max(area.min, egui::pos2(area.right(), split));
        let bottom = egui::Rect::from_min_max(egui::pos2(area.left(), split), area.max);
        ui.scope_builder(egui::UiBuilder::new().max_rect(top), |ui| self.viewport(ui));
        ui.scope_builder(egui::UiBuilder::new().max_rect(bottom), |ui| {
            self.animation_bar(ui, shell);
        });
    }

    fn toolbar(&mut self, ui: &mut egui::Ui, shell: &mut Shell) {
        let buttons = [
            (Icon::Orbit, shell.t("Orbit")),
            (Icon::Hand, shell.t("Move")),
            (Icon::Rotate, shell.t("Rotate")),
            (Icon::Fit, shell.t("Scale")),
        ];
        let current = TOOLS.iter().position(|t| *t == self.tool).unwrap_or(0);
        if let Some(i) = tool_group(ui, &buttons, current) {
            self.tool = TOOLS[i];
        }
        ui.separator();
        if icon_button(ui, Icon::Cube, &shell.t("Face mode"), self.face_mode).clicked() {
            self.face_mode = !self.face_mode;
            self.face = None;
        }
        ui.add_enabled_ui(self.face.is_some(), |ui| {
            if icon_button(ui, Icon::Up, &shell.t("Extrude"), false).clicked() {
                self.extrude();
            }
        });
        if icon_button(ui, Icon::Bone, &shell.t("Bone mode"), self.bone_mode).clicked() {
            self.bone_mode = !self.bone_mode;
        }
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
            if ui.button(shell.t("Import OBJ…")).clicked() {
                shell.open("import", "Import OBJ…", &["obj"]);
                ui.close();
            }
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
        let faces: usize = self.scene.objects.iter().map(|o| o.mesh.faces.len()).sum();
        format!("{name}{mark}  |  {faces} △")
    }

    fn update(&mut self, ctx: &egui::Context, shell: &mut Shell) {
        if let Some(outcome) = self.rendering.as_ref().and_then(Job::poll) {
            self.rendering = None;
            match outcome {
                Some(Ok(path)) => {
                    shell.exported(&path);
                    shell.info(shell.t("Image rendered"));
                }
                Some(Err(e)) => shell.error(e),
                None => shell.error("the render stopped unexpectedly"),
            }
        }
        if self.playing {
            self.time += ctx.input(|i| i.stable_dt).min(0.1);
            if self.time >= self.scene.duration {
                self.time = 0.0;
            }
            ctx.request_repaint();
        }
        self.time = self.time.min(self.scene.duration);
        if let Some(to) = self.fly {
            // Glide, unless animations are off.
            let instant = ctx.global_style().animation_time <= 0.0;
            let k = if instant {
                1.0
            } else {
                1.0 - (-ctx.input(|i| i.stable_dt).min(0.05) * 12.0).exp()
            };
            let left = sub(to, self.camera.target);
            self.camera.target = add(self.camera.target, scale(left, k));
            if instant || math::dot(left, left) < 1e-4 {
                self.camera.target = to;
                self.fly = None;
            }
            ctx.request_repaint();
        }
        if shell.shortcut(ctx, "transport.play", "Space") {
            self.toggle_play();
        }
        if shell.shortcut(ctx, "edit.keyframe", "I") {
            self.toggle_key();
        }
        if shell.shortcut(ctx, "edit.bones", "B") {
            self.bone_mode = !self.bone_mode;
        }
        if self.busy() {
            ctx.request_repaint_after(std::time::Duration::from_millis(100));
        }
        if !ctx.input(|i| i.pointer.any_down()) && !ctx.egui_wants_keyboard_input() {
            self.commit();
        }
        for (key, tool) in [
            ("Q", Tool::Orbit),
            ("G", Tool::Move),
            ("R", Tool::Rotate),
            ("S", Tool::Scale),
        ] {
            if shell.shortcut(ctx, &format!("tool.{tool:?}"), key) {
                self.tool = tool;
            }
        }
        if shell.shortcut(ctx, "edit.faces", "V") {
            self.face_mode = !self.face_mode;
            self.face = None;
        }
        if shell.shortcut(ctx, "edit.extrude", "E") {
            self.extrude();
        }
        if shell.shortcut(ctx, "view.focus", "F") {
            self.focus();
        }
        if shell.shortcut(ctx, "edit.duplicate", "Shift+D") {
            self.duplicate();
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
        Some(render::photo(
            &self.scene,
            &self.camera,
            1920,
            1080,
            self.time,
        ))
    }

    fn file_chosen(&mut self, tag: &str, path: PathBuf, shell: &mut Shell) {
        let written = |result: std::io::Result<()>, path: &Path, shell: &mut Shell| match result {
            Ok(()) => {
                shell.exported(path);
                shell.info(shell.t("Model exported"));
            }
            Err(e) => shell.error(e),
        };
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
            "import" => self.file_dropped(path, shell),
            "obj" => {
                let path = path.with_extension("obj");
                written(
                    std::fs::write(&path, formats::to_obj(&self.scene)),
                    &path,
                    shell,
                );
            }
            "stl" => {
                let path = path.with_extension("stl");
                written(
                    std::fs::write(&path, formats::to_stl(&self.scene)),
                    &path,
                    shell,
                );
            }
            "gif" | "mp4" if !self.busy() => {
                if tag == "mp4" && !pixel_media::ffmpeg::available() {
                    shell.error(shell.t("MP4 export needs FFmpeg; export a GIF instead."));
                    return;
                }
                let (scene, camera, video) = (self.scene.clone(), self.camera, tag == "mp4");
                self.rendering = Some(Job::spawn(move || {
                    if video {
                        export::mp4(&scene, &camera, &path)
                    } else {
                        export::gif(&scene, &camera, &path)
                    }
                }));
            }
            "render" if !self.busy() => {
                let path = path.with_extension("png");
                let (scene, camera, time) = (self.scene.clone(), self.camera, self.time);
                self.rendering = Some(Job::spawn(move || {
                    images::save_png(&render::photo(&scene, &camera, 1920, 1080, time), &path)?;
                    Ok(path)
                }));
            }
            _ => {}
        }
    }

    fn file_dropped(&mut self, path: PathBuf, shell: &mut Shell) {
        let obj = path
            .extension()
            .is_some_and(|e| e.eq_ignore_ascii_case("obj"));
        if obj {
            if let Err(e) = self.import_obj(&path) {
                shell.error(e);
            }
        } else if kind_of(&path) == MediaKind::Project {
            self.file_chosen("open", path, shell);
        } else {
            shell.error(format!("Unsupported file: {}", path.display()));
        }
    }
}

#[cfg(all(target_os = "android", feature = "android-entry"))]
#[no_mangle]
fn android_main(app: pixel_ui::AndroidApp) {
    pixel_ui::run_android(app, App::default, ICON);
}
