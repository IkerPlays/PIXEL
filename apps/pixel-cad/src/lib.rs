//! PIXEL CAD: 2D technical drawing.

pub mod drawing;

use drawing::{
    arc_through, arrows, dimension_line, distance, label, Drawing, Entity, Point, Shape,
};
use pixel_core::{AppInfo, Error, Result};
use pixel_media::{kind_of, MediaKind};
use pixel_project::Project;
use pixel_ui::{widgets, Dock, PanelSpec, PixelApp, Shell};
use std::path::{Path, PathBuf};

pub const ICON: &[u8] = include_bytes!("../../../shared/icons/pixel-cad.png");
pub const INFO: AppInfo = AppInfo {
    id: "pixel-cad",
    name: "PIXEL CAD",
    tagline: "2D technical drawing with exact sizes.",
    accent: [80, 170, 200],
};

const ENTRY: &str = "drawing.json";
const UNDO: usize = 200;
/// How close in screen points the cursor snaps and picks.
const REACH: f32 = 10.0;

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum Tool {
    #[default]
    Select,
    Line,
    Rect,
    Circle,
    /// Start, a point on the curve, end.
    Arc,
    Dimension,
}

pub struct App {
    pub drawing: Drawing,
    saved: Drawing,
    pub tool: Tool,
    pub layer: usize,
    pub selected: Option<usize>,
    /// Points already placed for the shape being drawn.
    pub points: Vec<Point>,
    pub grid: f32,
    /// Screen points per millimetre, and the drawing point at the middle.
    zoom: f32,
    centre: Point,
    moving: Option<Point>,
    project_path: Option<PathBuf>,
    undo: Vec<Drawing>,
    committed: Drawing,
}

impl Default for App {
    fn default() -> Self {
        Self {
            drawing: Drawing::default(),
            saved: Drawing::default(),
            tool: Tool::Select,
            layer: 0,
            selected: None,
            points: Vec::new(),
            grid: 5.0,
            zoom: 3.0,
            centre: [50.0, 40.0],
            moving: None,
            project_path: None,
            undo: Vec::new(),
            committed: Drawing::default(),
        }
    }
}

impl App {
    pub fn unsaved(&self) -> bool {
        self.drawing != self.saved
    }

    pub fn add(&mut self, shape: Shape) {
        self.drawing.entities.push(Entity {
            shape,
            layer: self.layer,
        });
    }

    /// One point placed with the current tool; adds the shape when it is complete.
    pub fn place(&mut self, p: Point) {
        self.points.push(p);
        let shape = match (self.tool, self.points.as_slice()) {
            (Tool::Line, &[a, b]) if a != b => Some(Shape::Line { a, b }),
            (Tool::Rect, &[a, b]) if a[0] != b[0] && a[1] != b[1] => Some(Shape::Rect { a, b }),
            (Tool::Circle, &[c, edge]) if c != edge => Some(Shape::Circle {
                center: c,
                radius: distance(c, edge),
            }),
            (Tool::Arc, &[a, b, c]) => arc_through(a, b, c),
            (Tool::Dimension, &[a, b, at]) if a != b => {
                // The third point says how far to the side the line goes.
                let length = distance(a, b);
                let offset =
                    ((b[0] - a[0]) * (at[1] - a[1]) - (b[1] - a[1]) * (at[0] - a[0])) / length;
                Some(Shape::Dimension { a, b, offset })
            }
            _ => None,
        };
        let needed = match self.tool {
            Tool::Arc | Tool::Dimension => 3,
            _ => 2,
        };
        if let Some(shape) = shape {
            self.add(shape);
        }
        if self.points.len() >= needed {
            // Lines go on from where the last one ended.
            let next = (self.tool == Tool::Line).then_some(p);
            self.points.clear();
            self.points.extend(next);
        }
        if self.tool == Tool::Select {
            self.points.clear();
        }
    }

    /// Adds a copy of the chosen shape a little to the side and chooses it.
    pub fn duplicate(&mut self) {
        let Some(&entity) = self.selected.and_then(|i| self.drawing.entities.get(i)) else {
            return;
        };
        let by = if self.grid > 0.0 { self.grid } else { 5.0 };
        self.drawing.entities.push(Entity {
            shape: entity.shape.moved([by, -by]),
            ..entity
        });
        self.selected = Some(self.drawing.entities.len() - 1);
    }

    pub fn remove(&mut self) {
        if let Some(i) = self.selected.take() {
            if i < self.drawing.entities.len() {
                self.drawing.entities.remove(i);
            }
        }
    }

    pub fn commit(&mut self) {
        if self.drawing != self.committed {
            self.undo
                .push(std::mem::replace(&mut self.committed, self.drawing.clone()));
            if self.undo.len() > UNDO {
                self.undo.remove(0);
            }
        }
    }

    pub fn undo(&mut self) {
        self.commit();
        if let Some(drawing) = self.undo.pop() {
            self.drawing = drawing.clone();
            self.committed = drawing;
            self.selected = None;
            self.points.clear();
        }
    }

    /// Shows the whole drawing in a view of this size.
    pub fn fit(&mut self, view: [f32; 2]) {
        let [left, bottom, right, top] = self.drawing.bounds();
        self.centre = [(left + right) / 2.0, (bottom + top) / 2.0];
        let w = (right - left).max(10.0) * 1.2;
        let h = (top - bottom).max(10.0) * 1.2;
        self.zoom = (view[0] / w).min(view[1] / h).clamp(0.05, 100.0);
    }

    /// Adds the shapes of a DXF file to the current layer.
    pub fn import_dxf(&mut self, path: &Path) -> Result<usize> {
        if std::fs::metadata(path)?.len() > 16 << 20 {
            return Err(Error::msg("the file is too large"));
        }
        // Old files are not always UTF-8; only names would be affected.
        let text = String::from_utf8_lossy(&std::fs::read(path)?).into_owned();
        let (shapes, skipped) = drawing::read_dxf(&text);
        if shapes.is_empty() {
            return Err(Error::msg("no lines or circles in the file"));
        }
        for shape in shapes {
            self.add(shape);
        }
        self.fit([800.0, 600.0]);
        Ok(skipped)
    }

    fn project(&self, name: &str) -> Result<Project> {
        let mut project = Project::new(INFO.id, name);
        let json =
            serde_json::to_vec_pretty(&self.drawing).map_err(|e| Error::msg(e.to_string()))?;
        project.entries.insert(ENTRY.into(), json);
        Ok(project)
    }

    pub fn save_project(&mut self, path: &Path) -> Result<()> {
        let path = path.with_extension("pixel");
        let name = path.file_stem().unwrap_or_default().to_string_lossy();
        let project = self.project(&name)?;
        project.save(&path).map_err(|e| Error::msg(e.to_string()))?;
        self.project_path = Some(path);
        self.saved = self.drawing.clone();
        Ok(())
    }

    pub fn open_project(&mut self, path: &Path) -> Result<()> {
        let project = Project::load(path).map_err(|e| Error::msg(e.to_string()))?;
        let bytes = project
            .entries
            .get(ENTRY)
            .ok_or_else(|| Error::msg("the project has no drawing"))?;
        let drawing: Drawing = serde_json::from_slice(bytes)
            .map_err(|e| Error::msg(format!("invalid drawing: {e}")))?;
        if drawing.layers.is_empty()
            || drawing
                .entities
                .iter()
                .any(|e| e.layer >= drawing.layers.len())
        {
            return Err(Error::msg("the drawing has a missing layer"));
        }
        *self = Self {
            saved: drawing.clone(),
            committed: drawing.clone(),
            drawing,
            project_path: Some(path.to_path_buf()),
            ..Self::default()
        };
        self.fit([800.0, 600.0]);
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

    fn tools(&mut self, ui: &mut egui::Ui, shell: &mut Shell) {
        ui.horizontal_wrapped(|ui| {
            for (tool, name) in [
                (Tool::Select, "Select"),
                (Tool::Line, "Line"),
                (Tool::Rect, "Rectangle"),
                (Tool::Circle, "Circle"),
                (Tool::Arc, "Arc"),
                (Tool::Dimension, "Dimension"),
            ] {
                if ui
                    .selectable_label(self.tool == tool, shell.t(name))
                    .clicked()
                {
                    self.tool = tool;
                    self.points.clear();
                    self.selected = None;
                }
            }
        });
        widgets::slider(
            ui,
            &shell.t("Grid"),
            &mut self.grid,
            0.0..=50.0,
            false,
            |v| format!("{v:.0} mm"),
        );
        ui.separator();
        ui.label(shell.t("Layers"));
        for (i, layer) in self.drawing.layers.iter_mut().enumerate() {
            ui.horizontal(|ui| {
                ui.checkbox(&mut layer.visible, "");
                ui.color_edit_button_srgb(&mut layer.color);
                if ui.selectable_label(i == self.layer, &layer.name).clicked() {
                    self.layer = i;
                }
            });
        }
        if ui.button(shell.t("Add layer")).clicked() {
            let name = format!("{} {}", shell.t("Layer"), self.drawing.layers.len() + 1);
            self.drawing.layers.push(drawing::Layer {
                name,
                color: [140, 220, 140],
                visible: true,
            });
            self.layer = self.drawing.layers.len() - 1;
        }
    }

    fn properties(&mut self, ui: &mut egui::Ui, shell: &mut Shell) {
        let layers: Vec<String> = self.drawing.layers.iter().map(|l| l.name.clone()).collect();
        let selected = self.selected;
        let Some(entity) = selected.and_then(|i| self.drawing.entities.get_mut(i)) else {
            ui.weak(shell.t("Select a shape to edit its sizes."));
            return;
        };
        let number = |ui: &mut egui::Ui, name: &str, value: &mut f32| {
            ui.horizontal(|ui| {
                ui.label(name);
                ui.add(
                    egui::DragValue::new(value)
                        .speed(0.5)
                        .suffix(" mm")
                        .max_decimals(2),
                );
            });
        };
        match &mut entity.shape {
            Shape::Line { a, b } | Shape::Rect { a, b } => {
                number(ui, "X1", &mut a[0]);
                number(ui, "Y1", &mut a[1]);
                number(ui, "X2", &mut b[0]);
                number(ui, "Y2", &mut b[1]);
                let size = format!(
                    "{} × {} mm",
                    label([a[0], 0.0], [b[0], 0.0]),
                    label([0.0, a[1]], [0.0, b[1]])
                );
                ui.weak(size);
            }
            Shape::Circle { center, radius } => {
                number(ui, "X", &mut center[0]);
                number(ui, "Y", &mut center[1]);
                number(ui, &shell.t("Radius"), radius);
                *radius = radius.max(0.01);
            }
            Shape::Arc {
                center,
                radius,
                start,
                sweep,
            } => {
                number(ui, "X", &mut center[0]);
                number(ui, "Y", &mut center[1]);
                number(ui, &shell.t("Radius"), radius);
                *radius = radius.max(0.01);
                for (name, value, range) in
                    [("Start", start, 0.0..=360.0), ("Angle", sweep, 1.0..=360.0)]
                {
                    ui.horizontal(|ui| {
                        ui.label(shell.t(name));
                        ui.add(egui::DragValue::new(value).range(range).suffix("°"));
                    });
                }
            }
            Shape::Dimension { a, b, offset } => {
                ui.label(format!("{} mm", label(*a, *b)));
                number(ui, &shell.t("Offset"), offset);
            }
        }
        ui.horizontal_wrapped(|ui| {
            for (i, name) in layers.iter().enumerate() {
                ui.selectable_value(&mut entity.layer, i, name);
            }
        });
        let middle = entity.shape.middle();
        ui.horizontal_wrapped(|ui| {
            if ui.button(shell.t("Rotate")).clicked() {
                entity.shape = entity.shape.turned(middle);
            }
            if ui.button(shell.t("Flip horizontal")).clicked() {
                entity.shape = entity.shape.mirrored(middle, true);
            }
            if ui.button(shell.t("Flip vertical")).clicked() {
                entity.shape = entity.shape.mirrored(middle, false);
            }
        });
        let mut copy = false;
        ui.horizontal_wrapped(|ui| {
            copy = ui.button(shell.t("Duplicate")).clicked();
            if ui.button(shell.t("Delete")).clicked() {
                self.remove();
            }
        });
        if copy {
            self.duplicate();
        }
    }

    fn canvas(&mut self, ui: &mut egui::Ui) {
        let size = ui.available_size();
        let (rect, response) = ui.allocate_exact_size(size, egui::Sense::click_and_drag());
        let painter = ui.painter_at(rect);
        // Zoom about the pointer, pan with the middle or right button.
        if let Some(pointer) = response.hover_pos() {
            let factor = ui.input(|i| i.zoom_delta() * (i.smooth_scroll_delta().y / 300.0).exp());
            if factor != 1.0 {
                let zoom = (self.zoom * factor).clamp(0.05, 100.0);
                let from = pointer - rect.center();
                let k = 1.0 / self.zoom - 1.0 / zoom;
                self.centre = [self.centre[0] + from.x * k, self.centre[1] - from.y * k];
                self.zoom = zoom;
            }
        }
        if response.dragged_by(egui::PointerButton::Middle)
            || response.dragged_by(egui::PointerButton::Secondary)
        {
            let d = response.drag_delta() / self.zoom;
            self.centre = [self.centre[0] - d.x, self.centre[1] + d.y];
        }
        let (zoom, centre) = (self.zoom, self.centre);
        let screen =
            |p: Point| rect.center() + egui::vec2(p[0] - centre[0], centre[1] - p[1]) * zoom;
        let world = |p: egui::Pos2| {
            let d = (p - rect.center()) / zoom;
            [centre[0] + d.x, centre[1] - d.y]
        };
        // Grid lines, thinned out when they would be too close.
        let mut step = if self.grid > 0.0 { self.grid } else { 10.0 };
        while step * zoom < 8.0 {
            step *= 5.0;
        }
        let faint = ui.visuals().weak_text_color().gamma_multiply(0.2);
        let low = world(rect.left_bottom());
        let high = world(rect.right_top());
        for axis in 0..2 {
            let mut v = (low[axis] / step).floor() * step;
            while v <= high[axis] {
                let (a, b) = if axis == 0 {
                    ([v, low[1]], [v, high[1]])
                } else {
                    ([low[0], v], [high[0], v])
                };
                let width = if v == 0.0 { 2.0 } else { 1.0 };
                painter.line_segment([screen(a), screen(b)], egui::Stroke::new(width, faint));
                v += step;
            }
        }
        let accent = ui.visuals().selection.stroke.color;
        let font = egui::FontId::proportional(12.0);
        let draw = |shape: &Shape, color: egui::Color32, width: f32| {
            let stroke = egui::Stroke::new(width, color);
            if let Shape::Circle { center, radius } = *shape {
                painter.circle_stroke(screen(center), radius * zoom, stroke);
            }
            for (a, b) in shape.segments() {
                painter.line_segment([screen(a), screen(b)], stroke);
            }
            if let Shape::Dimension { a, b, offset } = *shape {
                let (from, to) = dimension_line(a, b, offset);
                for head in arrows(from, to, 10.0 / zoom) {
                    painter.add(egui::Shape::convex_polygon(
                        head.map(screen).to_vec(),
                        color,
                        egui::Stroke::NONE,
                    ));
                }
                let at = screen([(from[0] + to[0]) / 2.0, (from[1] + to[1]) / 2.0]);
                // Beside a steep line, above a flat one.
                let (shift, align) = if (b[1] - a[1]).abs() > (b[0] - a[0]).abs() {
                    (egui::vec2(5.0, 0.0), egui::Align2::LEFT_CENTER)
                } else {
                    (egui::vec2(0.0, -2.0), egui::Align2::CENTER_BOTTOM)
                };
                painter.text(at + shift, align, label(a, b), font.clone(), color);
            }
        };
        for (i, entity) in self.drawing.visible() {
            let [r, g, b] = self.drawing.layers[entity.layer].color;
            let mut color = egui::Color32::from_rgb(r, g, b);
            // Pale layer colors are unreadable on a light background.
            if !ui.visuals().dark_mode && u16::from(r) + u16::from(g) + u16::from(b) > 600 {
                color = egui::Color32::from_rgb(30, 32, 40);
            }
            if self.selected == Some(i) {
                draw(&entity.shape, accent, 3.0);
            } else {
                draw(&entity.shape, color, 1.5);
            }
        }
        let Some(pointer) = response.hover_pos().or(response.interact_pointer_pos()) else {
            return;
        };
        let raw = world(pointer);
        let snapped = self.drawing.snap(raw, REACH / zoom, self.grid);
        if self.tool == Tool::Select {
            if response.drag_started_by(egui::PointerButton::Primary) {
                let start = ui.input(|i| i.pointer.press_origin()).unwrap_or(pointer);
                self.selected = self.drawing.pick(world(start), REACH / zoom);
                self.moving = self
                    .selected
                    .map(|_| self.drawing.snap(world(start), REACH / zoom, self.grid));
            }
            if let (Some(from), Some(i)) = (self.moving, self.selected) {
                if response.dragged_by(egui::PointerButton::Primary) && snapped != from {
                    let by = [snapped[0] - from[0], snapped[1] - from[1]];
                    self.drawing.entities[i].shape = self.drawing.entities[i].shape.moved(by);
                    self.moving = Some(snapped);
                }
            }
            if response.clicked() {
                self.selected = self.drawing.pick(raw, REACH / zoom);
            }
            if response.drag_stopped() {
                self.moving = None;
            }
        } else {
            painter.circle_stroke(screen(snapped), 4.0, egui::Stroke::new(1.5, accent));
            if let Some(&from) = self.points.last() {
                let preview = match (self.tool, self.points.as_slice()) {
                    (Tool::Rect, _) => Shape::Rect {
                        a: from,
                        b: snapped,
                    },
                    (Tool::Circle, _) => Shape::Circle {
                        center: from,
                        radius: distance(from, snapped),
                    },
                    (Tool::Arc, &[a, b]) => {
                        arc_through(a, b, snapped).unwrap_or(Shape::Line { a, b: snapped })
                    }
                    (Tool::Dimension, &[a, b]) => {
                        let length = distance(a, b).max(f32::EPSILON);
                        let offset = ((b[0] - a[0]) * (snapped[1] - a[1])
                            - (b[1] - a[1]) * (snapped[0] - a[0]))
                            / length;
                        Shape::Dimension { a, b, offset }
                    }
                    _ => Shape::Line {
                        a: from,
                        b: snapped,
                    },
                };
                draw(&preview, accent, 1.0);
                painter.text(
                    screen(snapped) + egui::vec2(12.0, -12.0),
                    egui::Align2::LEFT_BOTTOM,
                    format!("{} mm", label(from, snapped)),
                    font.clone(),
                    accent,
                );
            }
            // The third point of a dimension places its line, so it does not snap.
            let third = self.tool == Tool::Dimension && self.points.len() == 2;
            if response.clicked_by(egui::PointerButton::Primary)
                || response.drag_stopped_by(egui::PointerButton::Primary)
            {
                self.place(if third { raw } else { snapped });
            } else if response.drag_started_by(egui::PointerButton::Primary)
                && self.points.is_empty()
            {
                let start = ui.input(|i| i.pointer.press_origin()).unwrap_or(pointer);
                let start = self.drawing.snap(world(start), REACH / zoom, self.grid);
                self.place(start);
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
                id: "tools",
                title: "Tools",
                dock: Dock::Left,
                size: 220.0,
            },
            PanelSpec {
                id: "shape",
                title: "Properties",
                dock: Dock::Right,
                size: 210.0,
            },
        ]
    }

    fn panel(&mut self, id: &str, ui: &mut egui::Ui, shell: &mut Shell) {
        match id {
            "tools" => self.tools(ui, shell),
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
            if ui.button(shell.t("Import DXF…")).clicked() {
                shell.open("import", "Import DXF…", &["dxf"]);
                ui.close();
            }
            if ui.button(shell.t("Export DXF…")).clicked() {
                shell.save("dxf", "Export DXF…", "drawing.dxf", &["dxf"]);
                ui.close();
            }
            if ui.button(shell.t("Export SVG…")).clicked() {
                shell.save("svg", "Export SVG…", "drawing.svg", &["svg"]);
                ui.close();
            }
            ui.separator();
            if ui.button(shell.t("Show everything")).clicked() {
                let size = ui.ctx().content_rect().size();
                self.fit([size.x * 0.5, size.y * 0.7]);
                ui.close();
            }
        });
    }

    fn status(&self) -> String {
        let mark = if self.unsaved() { " •" } else { "" };
        format!("mm · {}{mark}", self.drawing.entities.len())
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
        if ctx.input(|i| i.key_pressed(egui::Key::Escape)) {
            self.points.clear();
            self.selected = None;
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
            "import" => match self.import_dxf(&path) {
                Ok(0) => {}
                Ok(skipped) => {
                    let note = shell.t("Shapes that could not be read:");
                    shell.info(format!("{note} {skipped}"));
                }
                Err(e) => shell.error(e),
            },
            "dxf" | "svg" => {
                let path = path.with_extension(tag);
                let data = if tag == "dxf" {
                    self.drawing.dxf()
                } else {
                    self.drawing.svg()
                };
                let result = std::fs::write(&path, data).map_err(Error::from);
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
            _ if path
                .extension()
                .is_some_and(|e| e.eq_ignore_ascii_case("dxf")) =>
            {
                self.file_chosen("import", path, shell);
            }
            _ => shell.error(format!("Unsupported file: {}", path.display())),
        }
    }
}

#[cfg(all(target_os = "android", feature = "android-entry"))]
#[no_mangle]
fn android_main(app: pixel_ui::AndroidApp) {
    pixel_ui::run_android(app, App::default, ICON);
}
