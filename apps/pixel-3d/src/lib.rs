//! PIXEL 3D: a small 3D modeller.

pub mod formats;
pub mod math;
pub mod mesh;
pub mod render;
pub mod scene;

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
    picks: Picks,
    texture: egui::TextureHandle,
}

pub struct App {
    pub scene: Scene,
    pub camera: Camera,
    pub tool: Tool,
    pub selected: Option<usize>,
    pub face_mode: bool,
    pub face: Option<usize>,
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
            face: None,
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

    /// Centres the view on the selected object.
    pub fn focus(&mut self) {
        if let Some(position) = self.object().map(|o| o.position) {
            self.camera.target = position;
        }
    }

    /// Moves the selected face, or the whole object, by a world space offset.
    pub fn translate(&mut self, offset: Vec3) {
        let face = self.face;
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
            None => o.position = add(o.position, offset),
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
                if let Some(o) = self.object() {
                    o.rotation[1] = (o.rotation[1] + delta.x * 0.6) % 360.0;
                    o.rotation[0] = (o.rotation[0] + delta.y * 0.6) % 360.0;
                }
            }
            Tool::Scale => {
                if let Some(o) = self.object() {
                    let factor = ((delta.x - delta.y) * 0.008).exp();
                    o.scale = o.scale.map(|s| (s * factor).clamp(0.01, 100.0));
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

    pub fn save_project(&mut self, path: &Path) -> Result<()> {
        let path = path.with_extension("pixel");
        let name = path.file_stem().unwrap_or_default().to_string_lossy();
        let mut project = Project::new(INFO.id, &name);
        let json = serde_json::to_vec(&self.scene).map_err(|e| Error::msg(e.to_string()))?;
        project.entries.insert("scene.json".into(), json);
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
        }
        if let Some(o) = self.object() {
            ui.add(egui::TextEdit::singleline(&mut o.name).desired_width(f32::INFINITY));
            for (title, values, range) in [
                ("Position", &mut o.position, -20.0..=20.0),
                ("Rotation", &mut o.rotation, -180.0..=180.0),
                ("Scale", &mut o.scale, 0.05..=10.0),
            ] {
                ui.label(shell.t(title));
                ui.horizontal(|ui| {
                    for (value, axis) in values.iter_mut().zip(["X ", "Y ", "Z "]) {
                        ui.add(
                            egui::DragValue::new(value)
                                .speed(if title == "Rotation" { 1.0 } else { 0.05 })
                                .range(range.clone())
                                .max_decimals(2)
                                .prefix(axis),
                        );
                    }
                });
            }
            ui.checkbox(&mut o.smooth, shell.t("Smooth shading"));
            widgets::color_picker(ui, &mut o.color);
            ui.separator();
        }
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
        let fresh = self.view.as_ref().is_some_and(|v| {
            v.size == size && v.camera == self.camera && v.marks == marks && v.scene == self.scene
        });
        if !fresh {
            let options = Options {
                grid: true,
                selected: self.selected,
                face: self.face,
                edges: self.face_mode,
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
                picks,
                texture,
            });
        }
        let Some(view) = &self.view else { return };
        egui::Image::new(&view.texture).paint_at(ui, area);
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

    fn workspace(&mut self, ui: &mut egui::Ui, _shell: &mut Shell) {
        self.viewport(ui);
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
            "render" if !self.busy() => {
                let path = path.with_extension("png");
                let (scene, camera) = (self.scene.clone(), self.camera);
                self.rendering = Some(Job::spawn(move || {
                    images::save_png(&render::photo(&scene, &camera, 1920, 1080), &path)?;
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
