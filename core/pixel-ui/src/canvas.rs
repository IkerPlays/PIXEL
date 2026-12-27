//! Interactive paint canvas plus the brush and layer panels shared by Draw and Motion.

use crate::icons::{icon_button, Icon};
use crate::shell::Shell;
use egui::{
    pos2, vec2, Color32, ColorImage, Event, PointerButton, Pos2, Rect, Sense, TextureHandle,
    TextureOptions, Vec2,
};
use pixel_renderer::{BlendMode, Brush, Document, History, Raster, Stroke};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Tool {
    Brush,
    Eraser,
    Pan,
}

pub struct CanvasEditor {
    pub tool: Tool,
    pub brush: Brush,
    pub zoom: f32,
    pub pan: Vec2,
    fit: bool,
    stroke: Option<Stroke>,
    composite: Option<Raster>,
    texture: Option<TextureHandle>,
    checker: Option<TextureHandle>,
    pressure: f32,
}

impl Default for CanvasEditor {
    fn default() -> Self {
        Self {
            tool: Tool::Brush,
            brush: Brush::default(),
            zoom: 1.0,
            pan: Vec2::ZERO,
            fit: true,
            stroke: None,
            composite: None,
            texture: None,
            checker: None,
            pressure: 1.0,
        }
    }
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
    }

    pub fn is_painting(&self) -> bool {
        self.stroke.is_some()
    }

    pub fn zoom_by(&mut self, factor: f32) {
        self.zoom = (self.zoom * factor).clamp(0.02, 64.0);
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

    pub fn show(&mut self, ui: &mut egui::Ui, doc: &mut Document, history: &mut History) {
        let area = ui.available_rect_before_wrap();
        let response = ui.allocate_rect(area, Sense::click_and_drag());
        let ctx = ui.ctx().clone();
        let size = vec2(doc.width as f32, doc.height as f32);
        if std::mem::take(&mut self.fit) {
            self.zoom = ((area.width() - 32.0) / size.x)
                .min((area.height() - 32.0) / size.y)
                .clamp(0.02, 16.0);
            self.pan = Vec2::ZERO;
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
        }

        let image_rect = Rect::from_center_size(area.center() + self.pan, size * self.zoom);
        let zoom = self.zoom;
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
                        self.finish_stroke(history);
                        self.pressure = 1.0;
                    } else if !panning
                        && touches.is_none()
                        && area.contains(pos)
                        && ctx.layer_id_at(pos).is_none_or(|l| l == layer)
                    {
                        let brush = Brush {
                            eraser: self.tool == Tool::Eraser,
                            ..self.brush
                        };
                        let mut stroke = Stroke::begin(doc, brush);
                        let p = to_canvas(pos);
                        let dirty = stroke.extend(doc, p.x, p.y, self.pressure);
                        self.stroke = Some(stroke);
                        if let Some(r) = dirty {
                            self.refresh(doc, r);
                        }
                    }
                }
                Event::PointerMoved(pos) => {
                    let p = to_canvas(pos);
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
        if !panning {
            if let Some(pointer) = response.hover_pos() {
                let radius = self.brush.size * 0.5 * self.zoom;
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
        for (tool, icon, label) in [
            (Tool::Brush, Icon::Brush, "Brush"),
            (Tool::Eraser, Icon::Eraser, "Eraser"),
            (Tool::Pan, Icon::Hand, "Pan"),
        ] {
            if icon_button(ui, icon, &shell.t(label), self.tool == tool).clicked() {
                self.tool = tool;
            }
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
        ui.separator();
        if icon_button(ui, Icon::Minus, &shell.t("Zoom out"), false).clicked() {
            self.zoom_by(0.8);
        }
        ui.label(format!("{:.0}%", self.zoom * 100.0));
        if icon_button(ui, Icon::Plus, &shell.t("Zoom in"), false).clicked() {
            self.zoom_by(1.25);
        }
        if icon_button(ui, Icon::Fit, &shell.t("Fit to window"), false).clicked() {
            self.fit();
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
        if shell.shortcut(ctx, "tool.pan", "H") {
            self.tool = Tool::Pan;
        }
    }

    pub fn color_panel(&mut self, ui: &mut egui::Ui) {
        let [r, g, b, _] = self.brush.color;
        let (rect, _) =
            ui.allocate_exact_size(vec2(ui.available_width().min(200.0), 28.0), Sense::hover());
        ui.painter()
            .rect_filled(rect, 5.0, Color32::from_rgb(r, g, b));
        // Hue is remembered so that dragging through black or grey does not lose it.
        let current = egui::ecolor::Hsva::from_srgb([r, g, b]);
        let id = ui.scope_id().with("hsv");
        let mut hsv = ui
            .data(|d| d.get_temp::<egui::ecolor::Hsva>(id))
            .filter(|h| h.to_srgb() == [r, g, b])
            .unwrap_or(current);
        let mut changed = false;
        for (value, name) in [(&mut hsv.h, "H"), (&mut hsv.s, "S"), (&mut hsv.v, "V")] {
            changed |= ui
                .add(
                    egui::Slider::new(value, 0.0..=1.0)
                        .show_value(false)
                        .text(name),
                )
                .changed();
        }
        if changed {
            let [r, g, b] = hsv.to_srgb();
            self.brush.color = [r, g, b, 255];
        }
        ui.data_mut(|d| d.insert_temp(id, hsv));
        ui.horizontal_wrapped(|ui| {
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
                let swatch = egui::Button::new("")
                    .fill(Color32::from_rgb(r, g, b))
                    .min_size(vec2(24.0, 24.0));
                if ui.add(swatch).clicked() {
                    self.brush.color = [r, g, b, 255];
                }
            }
        });
    }

    pub fn brush_panel(&mut self, ui: &mut egui::Ui, shell: &Shell) {
        ui.horizontal_wrapped(|ui| {
            for (name, size, hardness, opacity) in [
                ("Pencil", 4.0, 1.0, 1.0),
                ("Ink", 12.0, 0.9, 1.0),
                ("Soft", 48.0, 0.0, 0.6),
                ("Marker", 28.0, 0.8, 0.45),
            ] {
                let selected = (self.brush.size, self.brush.hardness, self.brush.opacity)
                    == (size, hardness, opacity);
                if ui.selectable_label(selected, name).clicked() {
                    (self.brush.size, self.brush.hardness, self.brush.opacity) =
                        (size, hardness, opacity);
                }
            }
        });
        ui.add(
            egui::Slider::new(&mut self.brush.size, 1.0..=300.0)
                .logarithmic(true)
                .text(shell.t("Size")),
        );
        ui.add(egui::Slider::new(&mut self.brush.hardness, 0.0..=1.0).text(shell.t("Hardness")));
        ui.add(egui::Slider::new(&mut self.brush.opacity, 0.05..=1.0).text(shell.t("Opacity")));
    }

    pub fn layers_panel(
        &mut self,
        ui: &mut egui::Ui,
        shell: &Shell,
        doc: &mut Document,
        history: &mut History,
    ) {
        ui.horizontal(|ui| {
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
        let mut changed = false;
        for index in (0..doc.layers.len()).rev() {
            ui.horizontal(|ui| {
                let layer = &mut doc.layers[index];
                let eye = if layer.visible {
                    Icon::Eye
                } else {
                    Icon::EyeOff
                };
                if icon_button(ui, eye, &shell.t("Show or hide"), false).clicked() {
                    layer.visible = !layer.visible;
                    changed = true;
                }
                if ui
                    .selectable_label(doc.active == index, layer.name.as_str())
                    .clicked()
                {
                    doc.active = index;
                }
            });
        }
        let layer = &mut doc.layers[doc.active];
        ui.horizontal(|ui| {
            ui.label(shell.t("Name"));
            ui.text_edit_singleline(&mut layer.name);
        });
        changed |= ui
            .add(egui::Slider::new(&mut layer.opacity, 0.0..=1.0).text(shell.t("Opacity")))
            .changed();
        egui::ComboBox::from_label(shell.t("Blend"))
            .selected_text(format!("{:?}", layer.blend))
            .show_ui(ui, |ui| {
                for mode in BlendMode::ALL {
                    changed |= ui
                        .selectable_value(&mut layer.blend, mode, format!("{mode:?}"))
                        .changed();
                }
            });
        if changed {
            self.invalidate();
        }
    }
}
