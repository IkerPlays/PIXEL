//! PIXEL Vector: logos, icons and illustrations made of editable curves.

pub mod boolean;
mod canvas;
pub mod doc;
pub mod render;
pub mod svg;
pub mod text;

use canvas::Drag;
use doc::{Contour, Document, Gradient, Node, Shape};
use pixel_core::{AppInfo, Error, Result};
use pixel_media::{kind_of, MediaKind};
use pixel_project::Project;
use pixel_ui::icons::{icon_button, tool_group, Icon};
use pixel_ui::{widgets, Dock, PanelSpec, PixelApp, Shell};
use std::path::{Path, PathBuf};

pub const ICON: &[u8] = include_bytes!("../../../shared/icons/pixel-vector.png");
pub const INFO: AppInfo = AppInfo {
    id: "pixel-vector",
    name: "PIXEL Vector",
    tagline: "Logos, icons and vector illustration.",
    accent: [255, 138, 61],
};

const ENTRY: &str = "vector.json";
const UNDO_LIMIT: usize = 100;
const PALETTE: [[u8; 3]; 5] = [
    [255, 107, 74],
    [47, 208, 138],
    [90, 140, 255],
    [255, 194, 61],
    [180, 110, 255],
];
const PAGES: [(&str, u32, u32); 4] = [
    ("Icon 1024", 1024, 1024),
    ("Logo 2000×1000", 2000, 1000),
    ("A4 poster", 1240, 1754),
    ("Screen 1920×1080", 1920, 1080),
];

/// Size in pixels, scale and offset a preview was drawn with.
type ViewKey = ((u32, u32), f32, [f32; 2]);

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Tool {
    #[default]
    Select,
    Node,
    Pen,
    Rectangle,
    Ellipse,
    Polygon,
    Star,
}

const TOOLS: [(Tool, Icon, &str, &str); 7] = [
    (Tool::Select, Icon::Pointer, "Select", "V"),
    (Tool::Node, Icon::Node, "Edit points", "A"),
    (Tool::Pen, Icon::Pen, "Pen", "P"),
    (Tool::Rectangle, Icon::Square, "Rectangle", "R"),
    (Tool::Ellipse, Icon::Circle, "Ellipse", "O"),
    (Tool::Polygon, Icon::Hexagon, "Polygon", "Y"),
    (Tool::Star, Icon::Star, "Star", "S"),
];

pub struct App {
    pub doc: Document,
    pub selected: Option<usize>,
    /// Other shapes chosen together with the selected one.
    also: Vec<usize>,
    /// Tapping adds to the selection (for screens without a Shift key).
    several: bool,
    pub snapping: bool,
    /// Lines the moving shapes are aligned with.
    guides: [Option<f32>; 2],
    /// Contour and node chosen with the point tool.
    node: Option<(usize, usize)>,
    pub tool: Tool,
    /// The shape the pen is adding points to.
    drawing: Option<usize>,
    drag: Option<Drag>,
    /// 1 fits the page in the window.
    zoom: f32,
    pan: egui::Vec2,
    sides: u32,
    text: String,
    text_size: f32,
    /// A font loaded for new text: its name and bytes. Inter otherwise.
    font: Option<(String, Vec<u8>)>,
    preview: Option<(Document, ViewKey, egui::TextureHandle)>,
    committed: Document,
    undo: Vec<Document>,
    redo: Vec<Document>,
    saved: Document,
    project_path: Option<PathBuf>,
}

impl Default for App {
    fn default() -> Self {
        Self::with_document(Document::default())
    }
}

impl App {
    fn with_document(doc: Document) -> Self {
        Self {
            committed: doc.clone(),
            saved: doc.clone(),
            doc,
            selected: None,
            also: Vec::new(),
            several: false,
            snapping: true,
            guides: [None; 2],
            node: None,
            tool: Tool::default(),
            drawing: None,
            drag: None,
            zoom: 1.0,
            pan: egui::Vec2::ZERO,
            sides: 5,
            text: "PIXEL".into(),
            text_size: 160.0,
            font: None,
            preview: None,
            undo: Vec::new(),
            redo: Vec::new(),
            project_path: None,
        }
    }

    pub fn is_selected(&self, index: usize) -> bool {
        self.selected == Some(index) || self.also.contains(&index)
    }

    /// Every chosen shape, from the bottom up.
    pub fn selection(&self) -> Vec<usize> {
        let mut all: Vec<usize> = self.also.iter().copied().chain(self.selected).collect();
        all.sort_unstable();
        all.dedup();
        all.retain(|&i| i < self.doc.shapes.len());
        all
    }

    /// The shapes grouped with this one, itself included.
    fn group_of(&self, index: usize) -> Vec<usize> {
        let group = self.doc.shapes.get(index).map_or(0, |s| s.group);
        if group == 0 {
            return vec![index];
        }
        (0..self.doc.shapes.len())
            .filter(|&i| self.doc.shapes[i].group == group)
            .collect()
    }

    fn free_group(&self) -> u64 {
        self.doc.shapes.iter().map(|s| s.group).max().unwrap_or(0) + 1
    }

    /// Keeps the chosen shapes together from now on.
    pub fn group(&mut self) {
        let chosen = self.selection();
        if chosen.len() > 1 {
            let group = self.free_group();
            for i in chosen {
                self.doc.shapes[i].group = group;
            }
        }
    }

    pub fn ungroup(&mut self) {
        for i in self.selection() {
            self.doc.shapes[i].group = 0;
        }
    }

    /// Selects only this shape and its group, or nothing.
    pub fn choose(&mut self, index: Option<usize>) {
        self.selected = index;
        self.also = index.map(|i| self.group_of(i)).unwrap_or_default();
        self.also.retain(|&i| Some(i) != index);
        self.node = None;
    }

    /// Adds a shape and its group to the selection or takes them out.
    pub fn toggle(&mut self, index: usize) {
        self.node = None;
        let members = self.group_of(index);
        if self.is_selected(index) {
            self.also.retain(|i| !members.contains(i));
            if self.selected.is_some_and(|i| members.contains(&i)) {
                self.selected = self.also.pop();
            }
        } else {
            self.also.extend(self.selected.replace(index));
            self.also.extend(members.iter().filter(|&&i| i != index));
        }
    }

    /// Lines the chosen shapes up with each other. `side` is 0 for the start,
    /// 1 for the middle and 2 for the end of the `axis`.
    pub fn align(&mut self, axis: usize, side: u8) {
        let chosen = self.selection();
        let Some((a, b)) =
            canvas::union(chosen.iter().filter_map(|&i| self.doc.shapes[i].bounds()))
        else {
            return;
        };
        let pick = |a: f32, b: f32| match side {
            0 => a,
            1 => (a + b) / 2.0,
            _ => b,
        };
        for i in chosen {
            if let Some((c, d)) = self.doc.shapes[i].bounds() {
                let mut by = [0.0; 2];
                by[axis] = pick(a[axis], b[axis]) - pick(c[axis], d[axis]);
                self.doc.shapes[i].translate(by);
            }
        }
    }

    pub fn unsaved(&self) -> bool {
        self.doc != self.saved
    }

    /// Makes what changed since the last call one undo step.
    pub fn commit(&mut self) {
        if self.doc != self.committed {
            self.undo
                .push(std::mem::replace(&mut self.committed, self.doc.clone()));
            if self.undo.len() > UNDO_LIMIT {
                self.undo.remove(0);
            }
            self.redo.clear();
        }
    }

    fn step(&mut self, forward: bool) {
        self.finish_path();
        self.commit();
        let (from, to) = if forward {
            (&mut self.redo, &mut self.undo)
        } else {
            (&mut self.undo, &mut self.redo)
        };
        if let Some(previous) = from.pop() {
            to.push(std::mem::replace(&mut self.doc, previous));
            self.committed = self.doc.clone();
            self.choose(self.selected.filter(|&i| i < self.doc.shapes.len()));
        }
    }

    pub fn undo(&mut self) {
        self.step(false);
    }

    pub fn redo(&mut self) {
        self.step(true);
    }

    pub fn set_tool(&mut self, tool: Tool) {
        if tool != self.tool {
            self.finish_path();
            self.node = None;
            self.tool = tool;
        }
    }

    fn name(&self, base: &str) -> String {
        format!("{base} {}", self.doc.shapes.len() + 1)
    }

    /// Adds a shape on top and selects it.
    pub fn add_shape(&mut self, contour: Contour) {
        let base = match self.tool {
            Tool::Ellipse => "Ellipse",
            Tool::Polygon => "Polygon",
            Tool::Star => "Star",
            Tool::Pen => "Path",
            _ => "Rectangle",
        };
        let mut shape = Shape::new(self.name(base), vec![contour]);
        let [r, g, b] = PALETTE[self.doc.shapes.len() % PALETTE.len()];
        shape.fill = Some([r, g, b, 255]);
        self.doc.shapes.push(shape);
        self.choose(Some(self.doc.shapes.len() - 1));
    }

    /// Text as outlines, centred on the page.
    pub fn add_text(&mut self, text: &str, size: f32) {
        let font = self.font.as_ref().map(|(_, bytes)| bytes.as_slice());
        let contours = text::outlines(font, text, size, [0.0, 0.0]);
        if contours.is_empty() {
            return;
        }
        let mut shape = Shape::new(self.name("Text"), contours);
        shape.fill = Some([28, 28, 32, 255]);
        if let Some((a, b)) = shape.bounds() {
            let page = [self.doc.width as f32, self.doc.height as f32];
            shape.translate([(page[0] - a[0] - b[0]) / 2.0, (page[1] - a[1] - b[1]) / 2.0]);
        }
        self.doc.shapes.push(shape);
        self.choose(Some(self.doc.shapes.len() - 1));
    }

    /// One click of the pen: starts a path, continues it or closes it.
    pub(crate) fn pen_point(&mut self, p: doc::Point, zoom: f32) {
        let current = self
            .drawing
            .and_then(|i| self.doc.shapes.get_mut(i))
            .and_then(|s| s.contours.last_mut());
        match current {
            Some(contour) => {
                let closes = contour.nodes.len() > 2
                    && contour
                        .nodes
                        .first()
                        .is_some_and(|f| (f.at[0] - p[0]).hypot(f.at[1] - p[1]) * zoom <= 12.0);
                if closes {
                    contour.closed = true;
                    self.drawing = None;
                } else {
                    contour.nodes.push(Node::corner(p));
                }
            }
            None => {
                self.add_shape(Contour {
                    nodes: vec![Node::corner(p)],
                    closed: false,
                });
                if let Some(shape) = self.doc.shapes.last_mut() {
                    shape.fill = None;
                    shape.stroke = Some([28, 28, 32, 255]);
                }
                self.drawing = self.selected;
            }
        }
    }

    /// Ends the path being drawn; a single point is not a path.
    pub fn finish_path(&mut self) {
        if let Some(i) = self.drawing.take() {
            let lonely = self
                .doc
                .shapes
                .get(i)
                .is_some_and(|s| s.nodes().count() < 2);
            if lonely {
                self.doc.shapes.remove(i);
                self.selected = None;
            }
        }
    }

    /// Makes one shape of the chosen ones, keeping the look of the bottom one.
    /// Where an even number of them overlap there is a hole.
    pub fn combine(&mut self) {
        let chosen = self.selection();
        let Some((&first, rest)) = chosen.split_first() else {
            return;
        };
        if rest.is_empty() {
            return;
        }
        self.finish_path();
        let mut shape = self.doc.shapes[first].clone();
        for &i in rest {
            shape
                .contours
                .extend(self.doc.shapes[i].contours.iter().cloned());
        }
        shape.even_odd = true;
        self.doc.shapes[first] = shape;
        for &i in rest.iter().rev() {
            self.doc.shapes.remove(i);
        }
        self.choose(Some(first));
    }

    /// Unites, cuts or intersects the chosen shapes into one with the look of
    /// the bottom one.
    pub fn boolean(&mut self, operation: boolean::Operation) -> Result<()> {
        let chosen = self.selection();
        let Some((&first, rest)) = chosen.split_first() else {
            return Ok(());
        };
        if rest.is_empty() {
            return Ok(());
        }
        self.finish_path();
        let others: Vec<&Shape> = rest.iter().map(|&i| &self.doc.shapes[i]).collect();
        let contours = boolean::apply(operation, &self.doc.shapes[first], &others);
        if contours.is_empty() {
            return Err(Error::msg("nothing is left of those shapes"));
        }
        let shape = &mut self.doc.shapes[first];
        shape.contours = contours;
        shape.even_odd = true;
        shape.group = 0;
        for &i in rest.iter().rev() {
            self.doc.shapes.remove(i);
        }
        self.choose(Some(first));
        Ok(())
    }

    /// Turns every contour of the selected shape into a shape of its own.
    pub fn break_apart(&mut self) {
        let Some(i) = self.selected.filter(|&i| i < self.doc.shapes.len()) else {
            return;
        };
        if self.doc.shapes[i].contours.len() < 2 {
            return;
        }
        self.finish_path();
        let whole = self.doc.shapes.remove(i);
        let parts: Vec<Shape> = whole
            .contours
            .iter()
            .enumerate()
            .map(|(n, contour)| {
                let mut part = whole.clone();
                part.name = format!("{} · {}", whole.name, n + 1);
                part.contours = vec![contour.clone()];
                part
            })
            .collect();
        let count = parts.len();
        self.doc.shapes.splice(i..i, parts);
        self.choose(Some(i + count - 1));
        self.also = (i..i + count - 1).collect();
    }

    pub fn delete(&mut self) {
        self.drawing = None;
        for i in self.selection().into_iter().rev() {
            self.doc.shapes.remove(i);
        }
        self.choose(None);
    }

    pub fn duplicate(&mut self) {
        // Copies of a group form a group of their own.
        let next = self.free_group();
        let copies: Vec<Shape> = self
            .selection()
            .into_iter()
            .map(|i| {
                let mut copy = self.doc.shapes[i].clone();
                if copy.group != 0 {
                    copy.group += next;
                }
                copy.name.push_str(" copy");
                copy.translate([24.0, 24.0]);
                copy
            })
            .collect();
        if copies.is_empty() {
            return;
        }
        let first = self.doc.shapes.len();
        self.doc.shapes.extend(copies);
        self.choose(Some(self.doc.shapes.len() - 1));
        self.also = (first..self.doc.shapes.len() - 1).collect();
    }

    fn restack(&mut self, up: bool) {
        let Some(i) = self.selected else { return };
        let other = if up { i + 1 } else { i.wrapping_sub(1) };
        if other < self.doc.shapes.len() {
            self.finish_path();
            self.doc.shapes.swap(i, other);
            self.choose(Some(other));
        }
    }

    /// Uses a font file for the text added from now on.
    pub fn load_font(&mut self, path: &Path) -> Result<()> {
        const LIMIT: u64 = 32 << 20;
        if std::fs::metadata(path)?.len() > LIMIT {
            return Err(Error::msg("the font file is too large"));
        }
        let bytes = std::fs::read(path)?;
        if !text::usable(&bytes) {
            return Err(Error::msg("this is not a TrueType or OpenType font"));
        }
        let name = path.file_stem().unwrap_or_default().to_string_lossy();
        self.font = Some((name.into_owned(), bytes));
        Ok(())
    }

    /// Replaces the document with an SVG drawing.
    pub fn import_svg(&mut self, path: &Path) -> Result<()> {
        let data = std::fs::read(path)?;
        let doc = svg::read(&data).map_err(Error::msg)?;
        *self = Self::with_document(doc);
        // Not yet a project: closing without saving would lose the conversion.
        self.saved = Document::default();
        Ok(())
    }

    /// What saving under `name` would write.
    fn project(&self, name: &str) -> Result<Project> {
        let mut project = Project::new(INFO.id, name);
        let json = serde_json::to_vec_pretty(&self.doc).map_err(|e| Error::msg(e.to_string()))?;
        project.entries.insert(ENTRY.into(), json);
        Ok(project)
    }

    pub fn save_project(&mut self, path: &Path) -> Result<()> {
        let path = path.with_extension("pixel");
        let name = path.file_stem().unwrap_or_default().to_string_lossy();
        let project = self.project(&name)?;
        project.save(&path).map_err(|e| Error::msg(e.to_string()))?;
        self.project_path = Some(path);
        self.saved = self.doc.clone();
        Ok(())
    }

    pub fn open_project(&mut self, path: &Path) -> Result<()> {
        let project = Project::load(path).map_err(|e| Error::msg(e.to_string()))?;
        let bytes = project
            .entries
            .get(ENTRY)
            .ok_or_else(|| Error::msg("the project has no drawing"))?;
        let doc: Document = serde_json::from_slice(bytes)
            .map_err(|e| Error::msg(format!("invalid drawing: {e}")))?;
        if !doc.valid() {
            return Err(Error::msg("the drawing has invalid values"));
        }
        let font = self.font.take();
        *self = Self::with_document(doc);
        self.font = font;
        self.project_path = Some(path.to_path_buf());
        Ok(())
    }

    fn save(&mut self, shell: &mut Shell, ask: bool) {
        match self.project_path.clone() {
            Some(path) if !ask => {
                let result = self.save_project(&path);
                shell.report(result, "Project saved");
            }
            _ => shell.save("save", "Save project…", "vector.pixel", &["pixel"]),
        }
    }

    fn export_buttons(&mut self, ui: &mut egui::Ui, shell: &mut Shell) {
        ui.horizontal_wrapped(|ui| {
            if ui.button("SVG").clicked() {
                shell.save("svg", "Export", "drawing.svg", &["svg"]);
            }
            if ui.button("PNG").clicked() {
                shell.save("png", "Export", "drawing.png", &["png"]);
            }
        });
    }

    fn shapes_panel(&mut self, ui: &mut egui::Ui, shell: &mut Shell) {
        ui.add(
            egui::TextEdit::multiline(&mut self.text)
                .desired_rows(1)
                .desired_width(f32::INFINITY),
        );
        widgets::slider(
            ui,
            &shell.t("Size"),
            &mut self.text_size,
            8.0..=600.0,
            true,
            |v| format!("{v:.0} px"),
        );
        ui.horizontal_wrapped(|ui| {
            let font = self
                .font
                .as_ref()
                .map_or("Inter", |(name, _)| name.as_str());
            ui.weak(font);
            if ui.button(shell.t("Load font…")).clicked() {
                shell.open("font", "Load font…", &["ttf", "otf"]);
            }
        });
        ui.horizontal_wrapped(|ui| {
            if ui.button(shell.t("Add text")).clicked() {
                let (text, size) = (self.text.clone(), self.text_size);
                self.finish_path();
                self.add_text(&text, size);
            }
            if ui.button(shell.t("Import SVG…")).clicked() {
                shell.open("import", "Import SVG…", &["svg"]);
            }
        });
        ui.horizontal_wrapped(|ui| {
            pixel_ui::widgets::switch(ui, &mut self.several, shell.t("Select several"));
            pixel_ui::widgets::switch(ui, &mut self.snapping, shell.t("Snap"));
        });
        ui.separator();
        for i in (0..self.doc.shapes.len()).rev() {
            let chosen = self.is_selected(i);
            ui.horizontal(|ui| {
                let shape = &mut self.doc.shapes[i];
                let eye = if shape.visible {
                    Icon::Eye
                } else {
                    Icon::EyeOff
                };
                if icon_button(ui, eye, &shell.t("Show or hide"), false).clicked() {
                    shape.visible = !shape.visible;
                }
                if ui.selectable_label(chosen, shape.name.as_str()).clicked() {
                    let extend = self.several || ui.input(|i| i.modifiers.shift);
                    self.finish_path();
                    if extend {
                        self.toggle(i);
                    } else {
                        self.choose(Some(i));
                    }
                }
            });
        }
        if self.selected.is_some() {
            ui.horizontal(|ui| {
                if icon_button(ui, Icon::Up, &shell.t("Move up"), false).clicked() {
                    self.restack(true);
                }
                if icon_button(ui, Icon::Down, &shell.t("Move down"), false).clicked() {
                    self.restack(false);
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

    fn properties_panel(&mut self, ui: &mut egui::Ui, shell: &mut Shell) {
        if matches!(self.tool, Tool::Polygon | Tool::Star) {
            let mut sides = self.sides as f32;
            widgets::slider(ui, &shell.t("Sides"), &mut sides, 3.0..=16.0, false, |v| {
                format!("{v:.0}")
            });
            self.sides = sides.round() as u32;
        }
        match self.selected.filter(|&i| i < self.doc.shapes.len()) {
            Some(_) if !self.also.is_empty() => self.group_properties(ui, shell),
            Some(index) => self.shape_properties(ui, shell, index),
            None => self.page_properties(ui, shell),
        }
        ui.separator();
        widgets::title(ui, &shell.t("Export"));
        self.export_buttons(ui, shell);
    }

    /// Controls for several shapes at once.
    fn group_properties(&mut self, ui: &mut egui::Ui, shell: &mut Shell) {
        widgets::title(
            ui,
            &format!("{} {}", self.selection().len(), shell.t("Shapes")),
        );
        let mut operation = None;
        ui.horizontal_wrapped(|ui| {
            for (label, op) in boolean::Operation::ALL {
                if ui
                    .button(shell.t(label))
                    .on_hover_text(shell.t("Curves become short straight lines."))
                    .clicked()
                {
                    operation = Some(op);
                }
            }
        });
        if let Some(operation) = operation {
            if let Err(e) = self.boolean(operation) {
                shell.error(e);
            }
            return;
        }
        if ui
            .button(shell.t("Combine"))
            .on_hover_text(shell.t("Overlapping parts become holes."))
            .clicked()
        {
            self.combine();
            return;
        }
        ui.horizontal_wrapped(|ui| {
            if ui.button(shell.t("Group")).clicked() {
                self.group();
            }
            let grouped = self
                .selection()
                .iter()
                .any(|&i| self.doc.shapes[i].group != 0);
            if grouped && ui.button(shell.t("Ungroup")).clicked() {
                self.ungroup();
            }
        });
        ui.label(shell.t("Align to each other"));
        ui.horizontal_wrapped(|ui| {
            for (label, axis, side) in [
                ("Left", 0, 0),
                ("Centre", 0, 1),
                ("Right", 0, 2),
                ("Top", 1, 0),
                ("Middle", 1, 1),
                ("Bottom", 1, 2),
            ] {
                if ui.button(shell.t(label)).clicked() {
                    self.align(axis, side);
                }
            }
        });
    }

    fn page_properties(&mut self, ui: &mut egui::Ui, shell: &Shell) {
        widgets::title(ui, &shell.t("Page"));
        ui.horizontal_wrapped(|ui| {
            for (label, width, height) in PAGES {
                let selected = (self.doc.width, self.doc.height) == (width, height);
                if ui.selectable_label(selected, shell.t(label)).clicked() {
                    (self.doc.width, self.doc.height) = (width, height);
                    (self.zoom, self.pan) = (1.0, egui::Vec2::ZERO);
                }
            }
        });
        let mut background = self.doc.background.is_some();
        if pixel_ui::widgets::switch(ui, &mut background, shell.t("Background")).changed() {
            self.doc.background = background.then_some([255, 255, 255]);
        }
        if let Some(color) = &mut self.doc.background {
            widgets::color_picker(ui, color);
        }
    }

    fn shape_properties(&mut self, ui: &mut egui::Ui, shell: &Shell, index: usize) {
        if self.tool == Tool::Node {
            self.point_properties(ui, shell, index);
        }
        if self.doc.shapes[index].contours.len() > 1 && ui.button(shell.t("Break apart")).clicked()
        {
            self.break_apart();
            return;
        }
        let page = [self.doc.width as f32, self.doc.height as f32];
        let shape = &mut self.doc.shapes[index];
        ui.add(egui::TextEdit::singleline(&mut shape.name).desired_width(f32::INFINITY));
        if let Some((a, b)) = shape.bounds() {
            let mut values = [a[0], a[1], b[0] - a[0], b[1] - a[1]];
            let before = values;
            ui.horizontal_wrapped(|ui| {
                for (value, label) in values.iter_mut().zip(["X", "Y", "W", "H"]) {
                    ui.add(
                        egui::DragValue::new(value)
                            .prefix(format!("{label} "))
                            .fixed_decimals(0),
                    );
                }
            });
            if values != before {
                let [x, y, w, h] = values;
                shape.fit(([x, y], [x + w.max(1.0), y + h.max(1.0)]));
            }
            ui.horizontal_wrapped(|ui| {
                for degrees in [-90.0, -15.0, 15.0, 90.0] {
                    if ui.button(format!("{degrees:+}°")).clicked() {
                        shape.rotate(degrees);
                    }
                }
            });
            ui.label(shell.t("Align to page"));
            ui.horizontal_wrapped(|ui| {
                let (w, h) = (b[0] - a[0], b[1] - a[1]);
                for (label, x, y) in [
                    ("Left", Some(0.0), None),
                    ("Centre", Some((page[0] - w) / 2.0), None),
                    ("Right", Some(page[0] - w), None),
                    ("Top", None, Some(0.0)),
                    ("Middle", None, Some((page[1] - h) / 2.0)),
                    ("Bottom", None, Some(page[1] - h)),
                ] {
                    if ui.button(shell.t(label)).clicked() {
                        shape.translate([x.map_or(0.0, |x| x - a[0]), y.map_or(0.0, |y| y - a[1])]);
                    }
                }
            });
        }
        ui.separator();
        paint_controls(ui, shell, "Fill", &mut shape.fill, [90, 140, 255, 255]);
        if let Some([r, g, b, a]) = shape.fill {
            let mut on = shape.gradient.is_some();
            if pixel_ui::widgets::switch(ui, &mut on, shell.t("Gradient")).changed() {
                // Starts towards a darker shade of the same colour.
                shape.gradient = on.then_some(Gradient {
                    to: [r / 3, g / 3, b / 3, a],
                    angle: 90.0,
                    radial: false,
                });
            }
            if let Some(gradient) = &mut shape.gradient {
                ui.push_id("gradient", |ui| {
                    let [r, g, b, _] = gradient.to;
                    let mut rgb = [r, g, b];
                    if widgets::color_picker(ui, &mut rgb) {
                        [gradient.to[0], gradient.to[1], gradient.to[2]] = rgb;
                    }
                    pixel_ui::widgets::switch(ui, &mut gradient.radial, shell.t("Radial"));
                    if !gradient.radial {
                        widgets::slider(
                            ui,
                            &shell.t("Angle"),
                            &mut gradient.angle,
                            -180.0..=180.0,
                            false,
                            |v| format!("{v:.0}°"),
                        );
                    }
                });
            }
        }
        ui.separator();
        ui.push_id("stroke", |ui| {
            paint_controls(ui, shell, "Outline", &mut shape.stroke, [28, 28, 32, 255]);
        });
        if shape.stroke.is_some() {
            widgets::slider(
                ui,
                &shell.t("Width"),
                &mut shape.width,
                0.5..=200.0,
                true,
                |v| format!("{v:.1} px"),
            );
            widgets::slider(
                ui,
                &shell.t("Dashes"),
                &mut shape.dash,
                0.0..=100.0,
                false,
                |v| {
                    if v < 1.0 {
                        "—".to_owned()
                    } else {
                        format!("{v:.0} px")
                    }
                },
            );
            if shape.dash < 1.0 {
                shape.dash = 0.0;
            }
        }
    }

    fn point_properties(&mut self, ui: &mut egui::Ui, shell: &Shell, index: usize) {
        let Some((c, n)) = self.node else {
            ui.weak(shell.t("Tap a point to edit it."));
            return;
        };
        let Some(contour) = self.doc.shapes[index].contours.get_mut(c) else {
            return;
        };
        if n >= contour.nodes.len() {
            return;
        }
        let mut choose = None;
        ui.horizontal_wrapped(|ui| {
            if ui.button(shell.t("Smooth point")).clicked() {
                smooth(contour, n);
            }
            if ui.button(shell.t("Corner point")).clicked() {
                contour.nodes[n] = Node::corner(contour.nodes[n].at);
            }
            if ui.button(shell.t("Add point")).clicked() {
                choose = contour.split(n).map(Some);
            }
            if ui.button(shell.t("Remove point")).clicked() && contour.nodes.len() > 2 {
                contour.nodes.remove(n);
                choose = Some(None);
            }
            let label = if contour.closed {
                "Open path"
            } else {
                "Close path"
            };
            if ui.button(shell.t(label)).clicked() {
                contour.closed = !contour.closed;
            }
        });
        if let Some(node) = choose {
            self.node = node.map(|n| (c, n));
        }
        ui.separator();
    }
}

/// Gives a node handles that follow the line between its neighbours.
fn smooth(contour: &mut Contour, index: usize) {
    let n = contour.nodes.len();
    let previous = contour.nodes[(index + n - 1) % n].at;
    let next = contour.nodes[(index + 1) % n].at;
    let node = &mut contour.nodes[index];
    let d = doc::sub(next, previous);
    let size = d[0].hypot(d[1]).max(1e-3);
    let reach = |other: doc::Point| (other[0] - node.at[0]).hypot(other[1] - node.at[1]) / 3.0;
    let (back, forth) = (reach(previous), reach(next));
    let unit = [d[0] / size, d[1] / size];
    node.before = doc::sub(node.at, [unit[0] * back, unit[1] * back]);
    node.after = doc::add(node.at, [unit[0] * forth, unit[1] * forth]);
    node.smooth = true;
}

/// A colour that can be switched off, with its opacity.
fn paint_controls(
    ui: &mut egui::Ui,
    shell: &Shell,
    label: &str,
    paint: &mut Option<[u8; 4]>,
    default: [u8; 4],
) {
    let mut on = paint.is_some();
    if pixel_ui::widgets::switch(ui, &mut on, shell.t(label)).changed() {
        *paint = on.then_some(default);
    }
    if let Some([r, g, b, a]) = paint {
        let mut rgb = [*r, *g, *b];
        if widgets::color_picker(ui, &mut rgb) {
            [*r, *g, *b] = rgb;
        }
        let mut opacity = f32::from(*a) / 255.0;
        if widgets::slider(
            ui,
            &shell.t("Opacity"),
            &mut opacity,
            0.0..=1.0,
            false,
            |v| format!("{:.0}%", v * 100.0),
        )
        .changed()
        {
            *a = (opacity * 255.0).round() as u8;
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
            panel("shapes", "Shapes", Dock::Left, 220.0),
            panel("properties", "Properties", Dock::Right, 260.0),
        ]
    }

    fn panel(&mut self, id: &str, ui: &mut egui::Ui, shell: &mut Shell) {
        match id {
            "shapes" => self.shapes_panel(ui, shell),
            _ => self.properties_panel(ui, shell),
        }
    }

    fn workspace(&mut self, ui: &mut egui::Ui, _shell: &mut Shell) {
        // Room for the floating toolbar.
        ui.add_space(64.0);
        self.canvas(ui);
    }

    fn toolbar(&mut self, ui: &mut egui::Ui, shell: &mut Shell) {
        let tools: Vec<(Icon, String)> = TOOLS
            .iter()
            .map(|(_, icon, label, key)| (*icon, format!("{} ({key})", shell.t(label))))
            .collect();
        let current = TOOLS.iter().position(|t| t.0 == self.tool).unwrap_or(0);
        if let Some(i) = tool_group(ui, &tools, current) {
            self.set_tool(TOOLS[i].0);
        }
        if ui.available_width() > 90.0 {
            ui.separator();
        }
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
            if ui.button(shell.t("Import SVG…")).clicked() {
                shell.open("import", "Import SVG…", &["svg"]);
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
            "{name}{mark}  |  {}×{}  |  {:.0}%",
            self.doc.width,
            self.doc.height,
            self.zoom * 100.0
        )
    }

    fn update(&mut self, ctx: &egui::Context, shell: &mut Shell) {
        // A drag, a path or a word being typed becomes one undo step when it ends.
        if !ctx.input(|i| i.pointer.any_down())
            && !ctx.egui_wants_keyboard_input()
            && self.drawing.is_none()
        {
            self.commit();
        }
        if ctx.egui_wants_keyboard_input() {
            return;
        }
        if ctx.input(|i| i.key_pressed(egui::Key::Enter) || i.key_pressed(egui::Key::Escape)) {
            self.finish_path();
        }
        for (i, (tool, .., key)) in TOOLS.iter().enumerate() {
            if shell.shortcut(ctx, &format!("vector.tool.{i}"), key) {
                self.set_tool(*tool);
            }
        }
        if shell.shortcut(ctx, "edit.ungroup", "Ctrl+Shift+G") {
            self.ungroup();
        }
        if shell.shortcut(ctx, "edit.group", "Ctrl+G") {
            self.group();
        }
        if shell.shortcut(ctx, "edit.delete", "Delete") {
            self.delete();
        }
        if shell.shortcut(ctx, "edit.duplicate", "Ctrl+D") {
            self.duplicate();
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
        self.finish_path();
        Some(render::picture(&self.doc))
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
            "import" | "font" => self.file_dropped(path, shell),
            "svg" | "png" => {
                self.finish_path();
                let path = path.with_extension(tag);
                let result = if tag == "svg" {
                    std::fs::write(&path, svg::write(&self.doc)).map_err(Error::from)
                } else {
                    pixel_media::images::save_png(&render::picture(&self.doc), &path)
                };
                if result.is_ok() {
                    shell.exported(&path);
                }
                shell.report(result, "Drawing exported");
            }
            _ => {}
        }
    }

    fn file_dropped(&mut self, path: PathBuf, shell: &mut Shell) {
        let svg = path
            .extension()
            .is_some_and(|e| e.eq_ignore_ascii_case("svg"));
        let font = path
            .extension()
            .is_some_and(|e| e.eq_ignore_ascii_case("ttf") || e.eq_ignore_ascii_case("otf"));
        if font {
            if let Err(e) = self.load_font(&path) {
                shell.error(e);
            }
        } else if kind_of(&path) == MediaKind::Project {
            self.file_chosen("open", path, shell);
        } else if svg {
            if let Err(e) = self.import_svg(&path) {
                shell.error(e);
            }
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
