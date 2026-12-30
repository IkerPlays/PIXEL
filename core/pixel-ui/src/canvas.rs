//! Interactive paint canvas plus the brush and layer panels shared by Draw and Motion.

use crate::icons::{icon_button, tool_group, Icon};
use crate::shell::Shell;
use crate::widgets;
use egui::{
    pos2, vec2, Color32, ColorImage, Event, PointerButton, Pos2, Rect, Sense, TextureHandle,
    TextureOptions, Vec2,
};
use pixel_renderer::{
    flood_fill_within, BlendMode, Brush, Document, History, Raster, Shape, Stroke,
};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Tool {
    Brush,
    Eraser,
    Fill,
    Picker,
    Line,
    Rectangle,
    Ellipse,
    Select,
    Pan,
}

impl Tool {
    fn shape(self) -> Option<Shape> {
        match self {
            Tool::Line => Some(Shape::Line),
            Tool::Rectangle => Some(Shape::Rectangle),
            Tool::Ellipse => Some(Shape::Ellipse),
            _ => None,
        }
    }
}

pub struct CanvasEditor {
    pub tool: Tool,
    pub brush: Brush,
    pub zoom: f32,
    pub pan: Vec2,
    fit: bool,
    /// Set once the user zooms or pans; until then the canvas follows the window size.
    moved: bool,
    area: Vec2,
    /// What is on screen; it eases towards `zoom` and `pan`.
    view_zoom: f32,
    view_pan: Vec2,
    stroke: Option<Stroke>,
    composite: Option<Raster>,
    texture: Option<TextureHandle>,
    checker: Option<TextureHandle>,
    pressure: f32,
    /// Where the drag of a shape started, in canvas pixels.
    shape_from: Option<Pos2>,
    /// Painting, filling and shapes stay inside; in canvas pixels.
    pub selection: Option<pixel_renderer::Rect>,
    /// Where the drag of a selection started.
    select_from: Option<Pos2>,
    /// Paint both halves at once.
    pub symmetry: bool,
    /// 0 follows the pointer exactly, towards 1 the line is steadier.
    pub stabilizer: f32,
    /// The smoothed pointer of the stroke in progress.
    steady: Pos2,
}

impl Default for CanvasEditor {
    fn default() -> Self {
        Self {
            tool: Tool::Brush,
            brush: Brush::default(),
            zoom: 1.0,
            pan: Vec2::ZERO,
            selection: None,
            select_from: None,
            fit: true,
            moved: false,
            area: Vec2::ZERO,
            view_zoom: 1.0,
            view_pan: Vec2::ZERO,
            stroke: None,
            composite: None,
            texture: None,
            checker: None,
            pressure: 1.0,
            shape_from: None,
            symmetry: false,
            stabilizer: 0.0,
            steady: Pos2::ZERO,
        }
    }
}

/// The whole pixels covered by a drag, inside the canvas. A click selects nothing.
fn dragged(doc: &Document, from: Pos2, to: Pos2) -> Option<pixel_renderer::Rect> {
    let cut = |v: f32, max: usize| (v.max(0.0) as usize).min(max);
    let area = Rect::from_two_pos(from, to);
    let rect = pixel_renderer::Rect {
        x0: cut(area.min.x.floor(), doc.width),
        y0: cut(area.min.y.floor(), doc.height),
        x1: cut(area.max.x.ceil(), doc.width),
        y1: cut(area.max.y.ceil(), doc.height),
    };
    let real = area.width() >= 1.0 || area.height() >= 1.0;
    (real && rect.x0 < rect.x1 && rect.y0 < rect.y1).then_some(rect)
}

fn color_image(width: usize, height: usize, rgba: &[u8]) -> ColorImage {
    ColorImage::from_rgba_unmultiplied([width, height], rgba)
}

impl CanvasEditor {
    /// Call after changing the document outside the canvas (undo, layers, frames…).
    pub fn invalidate(&mut self) {
        self.composite = None;
    }

    pub fn fit(&mut self) {
        self.fit = true;
        self.moved = false;
    }

    pub fn is_painting(&self) -> bool {
        self.stroke.is_some()
    }

    pub fn zoom_by(&mut self, factor: f32) {
        self.moved = true;
        self.zoom = (self.zoom * factor).clamp(0.02, 64.0);
    }

    /// The selection, cut to the canvas in case it has shrunk.
    fn clip(&self, doc: &Document) -> Option<pixel_renderer::Rect> {
        let s = self.selection?;
        let (x1, y1) = (s.x1.min(doc.width), s.y1.min(doc.height));
        (s.x0 < x1 && s.y0 < y1).then_some(pixel_renderer::Rect { x1, y1, ..s })
    }

    pub fn select_all(&mut self, doc: &Document) {
        self.selection = Some(doc.layers[doc.active].raster.full_rect());
    }

    /// Empties the selected part of the active layer.
    pub fn clear_selection(&mut self, doc: &mut Document, history: &mut History) {
        let Some(area) = self.clip(doc) else {
            return;
        };
        self.finish_stroke(history);
        let empty = vec![0; area.width() * area.height() * 4];
        if doc.layers[doc.active].raster.copy_rect(area) != empty {
            history.snapshot(doc);
            doc.layers[doc.active].raster.paste_rect(area, &empty);
            self.invalidate();
        }
    }

    /// Moves the selected pixels of the active layer, and the selection with them,
    /// as far as the edge of the canvas. What they leave behind is empty.
    pub fn nudge_selection(&mut self, doc: &mut Document, history: &mut History, by: [isize; 2]) {
        let Some(area) = self.clip(doc) else {
            return;
        };
        self.finish_stroke(history);
        let x0 = area
            .x0
            .saturating_add_signed(by[0])
            .min(doc.width - area.width());
        let y0 = area
            .y0
            .saturating_add_signed(by[1])
            .min(doc.height - area.height());
        let to = pixel_renderer::Rect {
            x0,
            y0,
            x1: x0 + area.width(),
            y1: y0 + area.height(),
        };
        if to == area {
            return;
        }
        history.snapshot(doc);
        let raster = &mut doc.layers[doc.active].raster;
        let data = raster.copy_rect(area);
        raster.paste_rect(area, &vec![0; data.len()]);
        // Empty pixels of the moved part leave what was already there.
        for (i, pixel) in data.chunks_exact(4).enumerate() {
            if pixel[3] > 0 {
                let (x, y) = (to.x0 + i % to.width(), to.y0 + i / to.width());
                raster.set_pixel(x, y, [pixel[0], pixel[1], pixel[2], pixel[3]]);
            }
        }
        self.selection = Some(to);
        self.invalidate();
    }

    /// Mirrors what the selection holds, on the active layer.
    pub fn flip_selection(&mut self, doc: &mut Document, history: &mut History, horizontal: bool) {
        let Some(area) = self.clip(doc) else {
            return;
        };
        self.finish_stroke(history);
        let (width, height) = (area.width(), area.height());
        let raster = &mut doc.layers[doc.active].raster;
        let data = raster.copy_rect(area);
        let mut turned = data.clone();
        for (i, pixel) in data.chunks_exact(4).enumerate() {
            let (mut x, mut y) = (i % width, i / width);
            if horizontal {
                x = width - 1 - x;
            } else {
                y = height - 1 - y;
            }
            turned[(y * width + x) * 4..][..4].copy_from_slice(pixel);
        }
        if turned == data {
            return;
        }
        history.snapshot(doc);
        doc.layers[doc.active].raster.paste_rect(area, &turned);
        self.invalidate();
    }

    /// Cuts the canvas down to the selection.
    pub fn crop_to_selection(&mut self, doc: &mut Document, history: &mut History) {
        let Some(area) = self.clip(doc) else {
            return;
        };
        self.finish_stroke(history);
        history.snapshot(doc);
        doc.crop(area);
        self.selection = None;
        self.invalidate();
        self.fit();
    }

    /// Ends a stroke in progress, keeping what was drawn.
    pub fn finish_stroke(&mut self, history: &mut History) {
        if let Some(stroke) = self.stroke.take() {
            stroke.finish(history);
        }
    }

    fn sync_texture(&mut self, ctx: &egui::Context, doc: &Document) {
        let stale = self
            .composite
            .as_ref()
            .is_none_or(|c| (c.width, c.height) != (doc.width, doc.height));
        if stale {
            let flat = doc.flatten();
            let image = color_image(flat.width, flat.height, &flat.pixels);
            match &mut self.texture {
                Some(t) => t.set(image, TextureOptions::NEAREST),
                None => {
                    self.texture = Some(ctx.load_texture("canvas", image, TextureOptions::NEAREST))
                }
            }
            self.composite = Some(flat);
        }
    }

    fn refresh(&mut self, doc: &Document, rect: pixel_renderer::Rect) {
        if let (Some(flat), Some(texture)) = (&mut self.composite, &mut self.texture) {
            doc.flatten_into(flat, rect);
            let part = color_image(rect.width(), rect.height(), &flat.copy_rect(rect));
            texture.set_partial([rect.x0, rect.y0], part, TextureOptions::NEAREST);
        }
    }

    /// Fill and colour picker act on a single press.
    fn tap(&mut self, doc: &mut Document, history: &mut History, x: usize, y: usize) {
        if x >= doc.width || y >= doc.height {
            return;
        }
        if self.tool == Tool::Picker {
            if let Some(c) = self.composite.as_ref().map(|c| c.pixel(x, y)) {
                if c[3] > 0 {
                    self.brush.color = [c[0], c[1], c[2], 255];
                    self.tool = Tool::Brush;
                }
            }
            return;
        }
        let mut color = self.brush.color;
        color[3] = (self.brush.opacity * 255.0).round() as u8;
        let clip = self.clip(doc);
        let outside = clip.is_some_and(|c| x < c.x0 || y < c.y0 || x >= c.x1 || y >= c.y1);
        if !outside && doc.layers[doc.active].raster.pixel(x, y) != color {
            history.snapshot(doc);
            flood_fill_within(doc, x, y, color, clip);
            self.invalidate();
        }
    }

    /// Paints the outline of the dragged shape with the current brush.
    fn draw_shape(&mut self, doc: &mut Document, history: &mut History, from: Pos2, to: Pos2) {
        let Some(shape) = self.tool.shape() else {
            return;
        };
        let brush = Brush {
            eraser: false,
            ..self.brush
        };
        let mut stroke = Stroke::begin(doc, brush)
            .mirrored(self.symmetry)
            .clipped(self.clip(doc));
        for (x, y) in shape.outline((from.x, from.y), (to.x, to.y)) {
            if let Some(r) = stroke.extend(doc, x, y, 1.0) {
                self.refresh(doc, r);
            }
        }
        stroke.finish(history);
    }

    pub fn show(&mut self, ui: &mut egui::Ui, doc: &mut Document, history: &mut History) {
        let area = ui.available_rect_before_wrap();
        let response = ui.allocate_rect(area, Sense::click_and_drag());
        let ctx = ui.ctx().clone();
        let size = vec2(doc.width as f32, doc.height as f32);
        // Room is left at the top for the floating toolbar.
        let top = 56.0;
        let first = self.texture.is_none();
        let mut snap = first;
        let resized = std::mem::replace(&mut self.area, area.size()) != area.size();
        if std::mem::take(&mut self.fit) || (resized && !self.moved) {
            self.zoom = ((area.width() - 48.0) / size.x)
                .min((area.height() - top - 48.0) / size.y)
                .clamp(0.02, 16.0);
            self.pan = vec2(0.0, top / 2.0);
        }
        self.sync_texture(&ctx, doc);

        // Zoom (wheel with Ctrl, pinch) and pan (scroll, middle drag, Space drag, pan tool).
        let touches = ctx.input(|i| i.multi_touch());
        if response.hovered() || touches.is_some() {
            let (zoom, scroll, pointer) = ctx.input(|i| {
                (
                    i.zoom_delta(),
                    i.smooth_scroll_delta(),
                    i.pointer.hover_pos(),
                )
            });
            snap |= zoom != 1.0 || scroll != Vec2::ZERO || touches.is_some();
            if zoom != 1.0 {
                let anchor = touches
                    .map(|t| t.center_pos)
                    .or(pointer)
                    .unwrap_or(area.center());
                let before = self.zoom;
                self.zoom_by(zoom);
                let from_center = anchor - area.center() - self.pan;
                self.pan -= from_center * (self.zoom / before - 1.0);
            }
            self.moved |= scroll != Vec2::ZERO || touches.is_some();
            self.pan += match touches {
                Some(t) => t.translation_delta,
                None => scroll,
            };
        }
        let panning = self.tool == Tool::Pan || ctx.input(|i| i.key_down(egui::Key::Space));
        if response.dragged_by(PointerButton::Middle)
            || (panning && response.dragged_by(PointerButton::Primary))
        {
            self.pan += response.drag_delta();
            self.moved = true;
            snap = true;
        }

        let animate = ui.style().animation_time > 0.0;
        let far = (self.view_zoom / self.zoom - 1.0).abs() > 0.002
            || (self.view_pan - self.pan).length() > 0.5;
        if snap || !animate || !far || self.stroke.is_some() {
            self.view_zoom = self.zoom;
            self.view_pan = self.pan;
        } else {
            let k = 1.0 - (-ctx.input(|i| i.stable_dt).min(0.05) * 16.0).exp();
            self.view_zoom *= (self.zoom / self.view_zoom).powf(k);
            self.view_pan += (self.pan - self.view_pan) * k;
            ctx.request_repaint();
        }
        let zoom = self.view_zoom;
        let image_rect = Rect::from_center_size(area.center() + self.view_pan, size * zoom);
        let to_canvas = move |p: Pos2| (p - image_rect.min) / zoom;

        if touches.is_some() {
            // A second finger means a gesture, not drawing.
            self.finish_stroke(history);
        }
        let events = ctx.input(|i| i.events.clone());
        let layer = ui.layer_id();
        for event in events {
            match event {
                Event::Touch { force, .. } => self.pressure = force.unwrap_or(1.0),
                Event::PointerButton {
                    pos,
                    button: PointerButton::Primary,
                    pressed,
                    ..
                } => {
                    if !pressed {
                        if let Some(from) = self.shape_from.take() {
                            self.draw_shape(doc, history, from, to_canvas(pos).to_pos2());
                        }
                        if let Some(from) = self.select_from.take() {
                            self.selection = dragged(doc, from, to_canvas(pos).to_pos2());
                        }
                        self.finish_stroke(history);
                        self.pressure = 1.0;
                    } else if !panning
                        && touches.is_none()
                        && area.contains(pos)
                        && ctx.layer_id_at(pos).is_none_or(|l| l == layer)
                    {
                        let p = to_canvas(pos);
                        if self.tool == Tool::Select {
                            self.select_from = Some(p.to_pos2());
                            continue;
                        }
                        if self.tool.shape().is_some() {
                            self.shape_from = Some(p.to_pos2());
                            continue;
                        }
                        if matches!(self.tool, Tool::Fill | Tool::Picker) {
                            if image_rect.contains(pos) {
                                self.tap(doc, history, p.x as usize, p.y as usize);
                            }
                            continue;
                        }
                        let brush = Brush {
                            eraser: self.tool == Tool::Eraser,
                            ..self.brush
                        };
                        let mut stroke = Stroke::begin(doc, brush)
                            .mirrored(self.symmetry)
                            .clipped(self.clip(doc));
                        self.steady = p.to_pos2();
                        let dirty = stroke.extend(doc, p.x, p.y, self.pressure);
                        self.stroke = Some(stroke);
                        if let Some(r) = dirty {
                            self.refresh(doc, r);
                        }
                    }
                }
                Event::PointerMoved(pos) => {
                    let raw = to_canvas(pos).to_pos2();
                    // The painted point trails the pointer.
                    let follow = 1.0 - self.stabilizer.clamp(0.0, 1.0) * 0.9;
                    self.steady += (raw - self.steady) * follow;
                    let p = self.steady;
                    let pressure = self.pressure;
                    let dirty = self
                        .stroke
                        .as_mut()
                        .and_then(|s| s.extend(doc, p.x, p.y, pressure));
                    if let Some(r) = dirty {
                        self.refresh(doc, r);
                    }
                }
                _ => {}
            }
        }

        let painter = ui.painter_at(area);
        let shadow = egui::epaint::Shadow {
            offset: [0, 10],
            blur: 36,
            spread: 0,
            color: Color32::from_black_alpha(90),
        };
        painter.add(shadow.as_shape(image_rect, 2.0));
        let checker = self.checker.get_or_insert_with(|| {
            let (a, b) = (Color32::from_gray(255), Color32::from_gray(214));
            ctx.load_texture(
                "checker",
                ColorImage::new([2, 2], vec![a, b, b, a]),
                TextureOptions::NEAREST_REPEAT,
            )
        });
        let tiles = image_rect.size() / 20.0;
        painter.image(
            checker.id(),
            image_rect,
            Rect::from_min_size(Pos2::ZERO, tiles),
            Color32::WHITE,
        );
        if let Some(texture) = &self.texture {
            let uv = Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0));
            painter.image(texture.id(), image_rect, uv, Color32::WHITE);
        }
        if self.symmetry {
            painter.vline(
                image_rect.center().x,
                image_rect.y_range(),
                egui::Stroke::new(1.0, ui.visuals().selection.stroke.color),
            );
        }

        // Preview of the shape being dragged.
        if let (Some(from), Some(shape), Some(pointer)) = (
            self.shape_from,
            self.tool.shape(),
            ctx.input(|i| i.pointer.latest_pos()),
        ) {
            let to = to_canvas(pointer);
            let points = shape
                .outline((from.x, from.y), (to.x, to.y))
                .into_iter()
                .map(|(x, y)| image_rect.min + vec2(x, y) * zoom)
                .collect();
            let [r, g, b, _] = self.brush.color;
            let width = (self.brush.size * zoom).max(1.0);
            painter.add(egui::Shape::line(
                points,
                egui::Stroke::new(width, Color32::from_rgb(r, g, b).gamma_multiply(0.7)),
            ));
        }
        let shown = match (self.select_from, ctx.input(|i| i.pointer.latest_pos())) {
            (Some(from), Some(pointer)) => dragged(doc, from, to_canvas(pointer).to_pos2()),
            _ => self.clip(doc),
        };
        if let Some(s) = shown {
            let at = |x: usize, y: usize| image_rect.min + vec2(x as f32, y as f32) * zoom;
            let frame = Rect::from_min_max(at(s.x0, s.y0), at(s.x1, s.y1));
            let corners = [
                frame.left_top(),
                frame.right_top(),
                frame.right_bottom(),
                frame.left_bottom(),
                frame.left_top(),
            ];
            painter.add(egui::Shape::line(
                corners.to_vec(),
                egui::Stroke::new(1.0, Color32::WHITE),
            ));
            painter.extend(egui::Shape::dashed_line(
                &corners,
                egui::Stroke::new(1.0, Color32::BLACK),
                5.0,
                5.0,
            ));
        }
        if !panning && matches!(self.tool, Tool::Brush | Tool::Eraser) {
            if let Some(pointer) = response.hover_pos() {
                let radius = self.brush.size * 0.5 * zoom;
                painter.circle_stroke(pointer, radius, (1.0, Color32::BLACK));
                painter.circle_stroke(pointer, radius + 1.0, (1.0, Color32::WHITE));
            }
        }
    }

    /// Tool buttons plus undo/redo.
    pub fn toolbar(
        &mut self,
        ui: &mut egui::Ui,
        shell: &Shell,
        doc: &mut Document,
        history: &mut History,
    ) {
        let tools = [
            Tool::Brush,
            Tool::Eraser,
            Tool::Fill,
            Tool::Picker,
            Tool::Line,
            Tool::Rectangle,
            Tool::Ellipse,
            Tool::Select,
            Tool::Pan,
        ];
        let buttons = [
            (Icon::Brush, shell.t("Brush")),
            (Icon::Eraser, shell.t("Eraser")),
            (Icon::Fill, shell.t("Fill")),
            (Icon::Picker, shell.t("Pick colour")),
            (Icon::Line, shell.t("Line")),
            (Icon::Square, shell.t("Rectangle")),
            (Icon::Circle, shell.t("Ellipse")),
            (Icon::Marquee, shell.t("Select")),
            (Icon::Hand, shell.t("Pan")),
        ];
        // Narrow screens pan with two fingers, so the pan tool, last, is left out.
        let narrow = ui.ctx().content_rect().width() < 640.0;
        let shown = tools.len() - usize::from(narrow);
        let current = tools.iter().position(|t| *t == self.tool).unwrap_or(0);
        if let Some(i) = tool_group(ui, &buttons[..shown], current.min(shown - 1)) {
            self.tool = tools[i];
        }
        ui.separator();
        ui.add_enabled_ui(history.can_undo(), |ui| {
            if icon_button(ui, Icon::Undo, &shell.t("Undo"), false).clicked() {
                self.undo(doc, history);
            }
        });
        ui.add_enabled_ui(history.can_redo(), |ui| {
            if icon_button(ui, Icon::Redo, &shell.t("Redo"), false).clicked() {
                self.redo(doc, history);
            }
        });
        // Narrow screens zoom by pinching.
        if ui.ctx().content_rect().width() >= 640.0 {
            ui.separator();
            if icon_button(ui, Icon::Minus, &shell.t("Zoom out"), false).clicked() {
                self.zoom_by(0.8);
            }
            ui.add_sized(
                [46.0, 20.0],
                egui::Label::new(format!("{:.0}%", self.zoom * 100.0)),
            );
            if icon_button(ui, Icon::Plus, &shell.t("Zoom in"), false).clicked() {
                self.zoom_by(1.25);
            }
            if icon_button(ui, Icon::Fit, &shell.t("Fit to window"), false).clicked() {
                self.fit();
            }
        }
    }

    pub fn undo(&mut self, doc: &mut Document, history: &mut History) {
        self.finish_stroke(history);
        if history.undo(doc) {
            self.invalidate();
        }
    }

    pub fn redo(&mut self, doc: &mut Document, history: &mut History) {
        if history.redo(doc) {
            self.invalidate();
        }
    }

    /// Returns true when an undo/redo or tool shortcut was handled.
    pub fn shortcuts(
        &mut self,
        ctx: &egui::Context,
        shell: &Shell,
        doc: &mut Document,
        history: &mut History,
    ) {
        if shell.shortcut(ctx, "edit.redo", "Ctrl+Shift+Z")
            || shell.shortcut(ctx, "edit.redo.alt", "Ctrl+Y")
        {
            self.redo(doc, history);
        }
        if shell.shortcut(ctx, "edit.undo", "Ctrl+Z") {
            self.undo(doc, history);
        }
        if shell.shortcut(ctx, "tool.brush", "B") {
            self.tool = Tool::Brush;
        }
        if shell.shortcut(ctx, "tool.eraser", "E") {
            self.tool = Tool::Eraser;
        }
        if shell.shortcut(ctx, "tool.fill", "G") {
            self.tool = Tool::Fill;
        }
        if shell.shortcut(ctx, "tool.picker", "I") {
            self.tool = Tool::Picker;
        }
        if shell.shortcut(ctx, "tool.line", "L") {
            self.tool = Tool::Line;
        }
        if shell.shortcut(ctx, "tool.rectangle", "R") {
            self.tool = Tool::Rectangle;
        }
        if shell.shortcut(ctx, "tool.ellipse", "O") {
            self.tool = Tool::Ellipse;
        }
        if shell.shortcut(ctx, "tool.pan", "H") {
            self.tool = Tool::Pan;
        }
        if shell.shortcut(ctx, "tool.select", "M") {
            self.tool = Tool::Select;
        }
        if shell.shortcut(ctx, "edit.select_all", "Ctrl+A") {
            self.select_all(doc);
        }
        if shell.shortcut(ctx, "edit.deselect", "Escape") {
            self.selection = None;
        }
        for (id, key, by) in [
            ("edit.nudge.left", "ArrowLeft", [-1, 0]),
            ("edit.nudge.right", "ArrowRight", [1, 0]),
            ("edit.nudge.up", "ArrowUp", [0, -1]),
            ("edit.nudge.down", "ArrowDown", [0, 1]),
        ] {
            if self.selection.is_some() && shell.shortcut(ctx, id, key) {
                self.nudge_selection(doc, history, by);
            }
        }
        if shell.shortcut(ctx, "edit.clear", "Delete")
            || shell.shortcut(ctx, "edit.clear.alt", "Backspace")
        {
            self.clear_selection(doc, history);
        }
    }

    pub fn color_panel(&mut self, ui: &mut egui::Ui) {
        let [r, g, b, _] = self.brush.color;
        let mut rgb = [r, g, b];
        if widgets::color_picker(ui, &mut rgb) {
            let [r, g, b] = rgb;
            self.brush.color = [r, g, b, 255];
        }
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing = vec2(4.0, 4.0);
            for [r, g, b] in [
                [20, 20, 24],
                [255, 255, 255],
                [128, 128, 136],
                [225, 50, 60],
                [245, 140, 30],
                [250, 210, 50],
                [70, 180, 80],
                [40, 170, 200],
                [60, 100, 230],
                [160, 80, 220],
            ] {
                let selected = self.brush.color[..3] == [r, g, b];
                if widgets::swatch(ui, Color32::from_rgb(r, g, b), selected).clicked() {
                    self.brush.color = [r, g, b, 255];
                }
            }
        });
    }

    pub fn brush_panel(&mut self, ui: &mut egui::Ui, shell: &Shell) {
        ui.columns(2, |columns| {
            for (index, (name, size, hardness, opacity)) in [
                ("Pencil", 4.0, 1.0, 1.0),
                ("Ink", 12.0, 0.9, 1.0),
                ("Soft", 48.0, 0.0, 0.6),
                ("Marker", 28.0, 0.8, 0.45),
            ]
            .into_iter()
            .enumerate()
            {
                let ui = &mut columns[index % 2];
                let selected = (self.brush.size, self.brush.hardness, self.brush.opacity)
                    == (size, hardness, opacity);
                let button = egui::Button::selectable(selected, shell.t(name))
                    .frame_when_inactive(true)
                    .min_size(vec2(ui.available_width(), ui.spacing().interact_size.y));
                if ui.add(button).clicked() {
                    (self.brush.size, self.brush.hardness, self.brush.opacity) =
                        (size, hardness, opacity);
                }
            }
        });
        let percent = |v: f32| format!("{:.0}%", v * 100.0);
        widgets::slider(
            ui,
            &shell.t("Size"),
            &mut self.brush.size,
            1.0..=300.0,
            true,
            |v| format!("{v:.0} px"),
        );
        widgets::slider(
            ui,
            &shell.t("Hardness"),
            &mut self.brush.hardness,
            0.0..=1.0,
            false,
            percent,
        );
        widgets::slider(
            ui,
            &shell.t("Opacity"),
            &mut self.brush.opacity,
            0.05..=1.0,
            false,
            percent,
        );
        widgets::slider(
            ui,
            &shell.t("Stabilizer"),
            &mut self.stabilizer,
            0.0..=1.0,
            false,
            percent,
        );
        crate::widgets::switch(ui, &mut self.symmetry, shell.t("Symmetry"));
    }

    pub fn layers_panel(
        &mut self,
        ui: &mut egui::Ui,
        shell: &Shell,
        doc: &mut Document,
        history: &mut History,
    ) {
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 2.0;
            type Action = fn(&mut Document);
            let actions: [(Icon, &str, Action); 5] = [
                (Icon::Plus, "Add layer", |d| {
                    let name = format!("Layer {}", d.layers.len() + 1);
                    d.add_layer(&name);
                }),
                (Icon::Copy, "Duplicate", Document::duplicate_active),
                (Icon::Up, "Move up", |d| d.move_active(1)),
                (Icon::Down, "Move down", |d| d.move_active(-1)),
                (Icon::Trash, "Delete", |d| {
                    d.remove_active();
                }),
            ];
            for (icon, label, action) in actions {
                if icon_button(ui, icon, &shell.t(label), false).clicked() {
                    self.finish_stroke(history);
                    history.snapshot(doc);
                    action(doc);
                    self.invalidate();
                }
            }
        });
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 2.0;
            type Action = fn(&mut Document);
            let actions: [(Icon, &str, Action, bool); 3] = [
                (
                    Icon::FlipHorizontal,
                    "Flip horizontal",
                    |d| d.flip_active(true),
                    true,
                ),
                (
                    Icon::FlipVertical,
                    "Flip vertical",
                    |d| d.flip_active(false),
                    true,
                ),
                (
                    Icon::MergeDown,
                    "Merge down",
                    |d| {
                        d.merge_down();
                    },
                    doc.active > 0,
                ),
            ];
            for (icon, label, action, enabled) in actions {
                ui.add_enabled_ui(enabled, |ui| {
                    if icon_button(ui, icon, &shell.t(label), false).clicked() {
                        self.finish_stroke(history);
                        history.snapshot(doc);
                        action(doc);
                        self.invalidate();
                    }
                });
            }
        });
        let mut changed = false;
        let count = doc.layers.len();
        for index in (0..count).rev() {
            // Keyed from the bottom so that a new layer on top animates in.
            let id = ui.scope_id().with(("layer", index));
            crate::motion::appear(ui, id, 0.0, |ui| {
                changed |= layer_row(ui, shell, doc, index);
            });
        }
        ui.add_space(4.0);
        let layer = &mut doc.layers[doc.active];
        ui.add(
            egui::TextEdit::singleline(&mut layer.name)
                .hint_text(shell.t("Name"))
                .margin(egui::Margin::symmetric(10, 6))
                .desired_width(f32::INFINITY),
        );
        changed |= widgets::slider(
            ui,
            &shell.t("Opacity"),
            &mut layer.opacity,
            0.0..=1.0,
            false,
            |v| format!("{:.0}%", v * 100.0),
        )
        .changed();
        ui.horizontal(|ui| {
            ui.weak(shell.t("Blend"));
            egui::ComboBox::from_id_salt("pixel-blend")
                .width(ui.available_width())
                .selected_text(format!("{:?}", layer.blend))
                .show_ui(ui, |ui| {
                    for mode in BlendMode::ALL {
                        changed |= ui
                            .selectable_value(&mut layer.blend, mode, format!("{mode:?}"))
                            .changed();
                    }
                });
        });
        if changed {
            self.invalidate();
        }
    }
}

/// One layer: highlighted when active, with its visibility toggle. Returns true when
/// the visibility changed.
fn layer_row(ui: &mut egui::Ui, shell: &Shell, doc: &mut Document, index: usize) -> bool {
    let height = ui.spacing().interact_size.y + 10.0;
    let (rect, response) =
        ui.allocate_exact_size(vec2(ui.available_width(), height), Sense::click());
    let selected = doc.active == index;
    let on = ui.ctx().animate_bool(response.id.with("on"), selected);
    let hover = ui.ctx().animate_bool(response.id, response.hovered());
    let visuals = ui.visuals();
    let accent = visuals.selection.stroke.color;
    ui.painter().rect_filled(
        rect,
        10.0,
        visuals
            .widgets
            .inactive
            .weak_bg_fill
            .gamma_multiply(0.5 + 0.5 * hover),
    );
    ui.painter()
        .rect_filled(rect, 10.0, accent.gamma_multiply(0.2 * on));
    let mark = Rect::from_center_size(
        pos2(rect.left() + 2.0, rect.center().y),
        vec2(3.0, (height - 14.0) * on),
    );
    ui.painter().rect_filled(mark, 2.0, accent);

    let layer = &mut doc.layers[index];
    let text = if layer.visible {
        visuals.text_color()
    } else {
        visuals.weak_text_color()
    };
    ui.painter().text(
        pos2(rect.left() + 46.0, rect.center().y),
        egui::Align2::LEFT_CENTER,
        &layer.name,
        egui::TextStyle::Body.resolve(ui.style()),
        text,
    );
    let enabled = ui.is_enabled();
    response.widget_info(|| {
        egui::WidgetInfo::selected(egui::Role::Button, enabled, selected, &layer.name)
    });
    if response.clicked() {
        doc.active = index;
    }
    let eye_rect = Rect::from_center_size(
        pos2(rect.left() + 24.0, rect.center().y),
        Vec2::splat(height - 4.0),
    );
    let mut child = ui.new_child(egui::UiBuilder::new().max_rect(eye_rect).id_salt(index));
    let layer = &mut doc.layers[index];
    let eye = if layer.visible {
        Icon::Eye
    } else {
        Icon::EyeOff
    };
    let clicked = icon_button(&mut child, eye, &shell.t("Show or hide"), false).clicked();
    if clicked {
        layer.visible = !layer.visible;
    }
    clicked
}
