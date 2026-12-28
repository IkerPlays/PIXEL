//! The drawing area: what the pointer does with each tool.

use crate::doc::{self, add, sub, Contour, Node, Point, Shape};
use crate::{render, App, Tool};
use egui::{pos2, vec2, Color32, Pos2, Rect, Sense, Stroke};

/// How close, in screen points, the pointer has to be to grab something.
const GRAB: f32 = 12.0;

/// What a drag is doing.
pub(crate) enum Drag {
    /// Moving the selection from where it was when the drag began.
    Move {
        from: Point,
        original: Vec<(usize, Shape)>,
    },
    /// Resizing from a corner; `fixed` is the opposite one.
    Scale {
        fixed: Point,
        original: Box<Shape>,
    },
    Anchor {
        contour: usize,
        node: usize,
        last: Point,
    },
    Handle {
        contour: usize,
        node: usize,
        after: bool,
    },
    /// Drawing a new shape from this corner.
    Create {
        from: Point,
    },
    /// Shaping the curve of the point just placed with the pen.
    Pull,
    Pan,
}

/// The view: screen position of the document's origin and points per document unit.
#[derive(Debug, Clone, Copy)]
pub(crate) struct View {
    pub origin: Pos2,
    pub zoom: f32,
}

impl View {
    fn screen(&self, p: Point) -> Pos2 {
        self.origin + vec2(p[0], p[1]) * self.zoom
    }

    fn document(&self, p: Pos2) -> Point {
        let d = (p - self.origin) / self.zoom;
        [d.x, d.y]
    }
}

/// The box around several boxes.
pub(crate) fn union(boxes: impl Iterator<Item = (Point, Point)>) -> Option<(Point, Point)> {
    boxes.reduce(|(a, b), (c, d)| {
        (
            [a[0].min(c[0]), a[1].min(c[1])],
            [b[0].max(d[0]), b[1].max(d[1])],
        )
    })
}

fn corners(a: Point, b: Point) -> [Point; 4] {
    [a, [b[0], a[1]], b, [a[0], b[1]]]
}

impl App {
    pub(crate) fn canvas(&mut self, ui: &mut egui::Ui) {
        let (area, response) = ui.allocate_exact_size(ui.available_size(), Sense::click_and_drag());
        let page = vec2(self.doc.width as f32, self.doc.height as f32);
        let fit = ((area.width() - 32.0) / page.x)
            .min((area.height() - 32.0) / page.y)
            .max(0.01);
        let zoom = fit * self.zoom;
        let view = View {
            origin: area.center() - page * zoom / 2.0 + self.pan,
            zoom,
        };

        if response.hovered() {
            let (scroll, pinch, pointer) = ui.input(|i| {
                (
                    i.smooth_scroll_delta.y,
                    i.zoom_delta(),
                    i.pointer.hover_pos(),
                )
            });
            let factor = pinch * (scroll * 0.002).exp();
            if let (true, Some(at)) = (factor != 1.0, pointer) {
                let next = (self.zoom * factor).clamp(0.1, 40.0);
                // The point under the pointer stays there.
                let ratio = next / self.zoom;
                self.pan += (at - area.center() - self.pan) * (1.0 - ratio);
                self.zoom = next;
            }
        }

        self.paint_page(ui, area, view);
        self.pointer(ui, &response, view);
        self.overlay(&ui.painter().with_clip_rect(area), ui.visuals(), view);
    }

    fn paint_page(&mut self, ui: &mut egui::Ui, area: Rect, view: View) {
        let ratio = ui.ctx().pixels_per_point().min(2.0);
        let size = (
            (area.width() * ratio).round().max(1.0) as u32,
            (area.height() * ratio).round().max(1.0) as u32,
        );
        let offset = (view.origin - area.min) * ratio;
        let key = (size, view.zoom * ratio, [offset.x, offset.y]);
        let fresh = self
            .preview
            .as_ref()
            .is_some_and(|(d, k, _)| *d == self.doc && *k == key);
        if !fresh {
            let raster = render::frame(&self.doc, size.0, size.1, key.1, key.2);
            let image = egui::ColorImage::from_rgba_unmultiplied(
                [raster.width, raster.height],
                &raster.pixels,
            );
            let texture = match self.preview.take() {
                Some((.., mut texture)) => {
                    texture.set(image, egui::TextureOptions::LINEAR);
                    texture
                }
                None => ui
                    .ctx()
                    .load_texture("vector", image, egui::TextureOptions::LINEAR),
            };
            self.preview = Some((self.doc.clone(), key, texture));
        }
        let painter = ui.painter().with_clip_rect(area);
        let page = Rect::from_two_pos(
            view.screen([0.0, 0.0]),
            view.screen([self.doc.width as f32, self.doc.height as f32]),
        );
        // The edge of the page, visible even without a background.
        painter.rect_stroke(
            page.expand(1.0),
            0.0,
            Stroke::new(1.0, ui.visuals().weak_text_color()),
            egui::StrokeKind::Outside,
        );
        if let Some((.., texture)) = &self.preview {
            let uv = Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0));
            painter.image(texture.id(), area, uv, Color32::WHITE);
        }
    }

    /// The first node or handle of the selected shape near `at`.
    fn grab_node(&self, at: Pos2, view: View) -> Option<Drag> {
        let shape = self.doc.shapes.get(self.selected?)?;
        let near = |p: Point| view.screen(p).distance(at) <= GRAB;
        // Handles first: they are drawn on top of their anchors.
        if let Some((c, n)) = self.node {
            let node = shape.contours.get(c)?.nodes.get(n)?;
            for (after, p) in [(true, node.after), (false, node.before)] {
                if p != node.at && near(p) {
                    return Some(Drag::Handle {
                        contour: c,
                        node: n,
                        after,
                    });
                }
            }
        }
        for (c, contour) in shape.contours.iter().enumerate() {
            for (n, node) in contour.nodes.iter().enumerate() {
                if near(node.at) {
                    return Some(Drag::Anchor {
                        contour: c,
                        node: n,
                        last: view.document(at),
                    });
                }
            }
        }
        None
    }

    fn pointer(&mut self, ui: &egui::Ui, response: &egui::Response, view: View) {
        let Some(pos) = response.interact_pointer_pos() else {
            if response.drag_stopped() {
                self.drag = None;
            }
            return;
        };
        let pan_key = ui.input(|i| i.pointer.middle_down() || i.key_down(egui::Key::Space));
        if response.drag_started() {
            // Where the button went down, not where it counts as a drag.
            let start = ui.input(|i| i.pointer.press_origin()).unwrap_or(pos);
            self.drag = if pan_key {
                Some(Drag::Pan)
            } else {
                self.press(start, view)
            };
        } else if response.clicked() && !pan_key {
            let extend = ui.input(|i| i.modifiers.shift);
            self.click(pos, view, extend);
        }
        if response.dragged() {
            self.drag_to(ui, response.drag_delta(), view.document(pos), view.zoom);
        }
        if response.drag_stopped() {
            self.release();
        }
    }

    fn press(&mut self, pos: Pos2, view: View) -> Option<Drag> {
        let p = view.document(pos);
        match self.tool {
            Tool::Select => {
                if let Some(shape) = self.selected.and_then(|i| self.doc.shapes.get(i)) {
                    if let Some((a, b)) = shape.bounds() {
                        let all = corners(a, b);
                        for (i, corner) in all.iter().enumerate() {
                            if view.screen(*corner).distance(pos) <= GRAB {
                                return Some(Drag::Scale {
                                    fixed: all[(i + 2) % 4],
                                    original: Box::new(shape.clone()),
                                });
                            }
                        }
                    }
                }
                let found = self.doc.pick(p, GRAB / view.zoom);
                // Dragging any chosen shape moves all of them.
                if !found.is_some_and(|i| self.is_selected(i)) {
                    self.choose(found);
                }
                found.map(|_| Drag::Move {
                    from: p,
                    original: self
                        .selection()
                        .into_iter()
                        .map(|i| (i, self.doc.shapes[i].clone()))
                        .collect(),
                })
            }
            Tool::Node => self.grab_node(pos, view).inspect(|drag| {
                if let Drag::Anchor { contour, node, .. } = drag {
                    self.node = Some((*contour, *node));
                }
            }),
            Tool::Pen => {
                self.pen_point(p, view.zoom);
                self.drawing.map(|_| Drag::Pull)
            }
            Tool::Rectangle | Tool::Ellipse | Tool::Star | Tool::Polygon => {
                self.add_shape(Contour::default());
                Some(Drag::Create { from: p })
            }
        }
    }

    fn click(&mut self, pos: Pos2, view: View, extend: bool) {
        let p = view.document(pos);
        match self.tool {
            Tool::Select => {
                let found = self.doc.pick(p, GRAB / view.zoom);
                match found {
                    Some(i) if extend || self.several => self.toggle(i),
                    _ => self.choose(found),
                }
            }
            Tool::Node => match self.grab_node(pos, view) {
                Some(Drag::Anchor { contour, node, .. }) => self.node = Some((contour, node)),
                Some(_) => {}
                None => {
                    self.choose(self.doc.pick(p, GRAB / view.zoom));
                }
            },
            Tool::Pen => self.pen_point(p, view.zoom),
            Tool::Rectangle | Tool::Ellipse | Tool::Star | Tool::Polygon => {
                let half = 0.1 * self.doc.width.min(self.doc.height) as f32;
                let contour =
                    self.primitive([p[0] - half, p[1] - half], [p[0] + half, p[1] + half]);
                self.add_shape(contour);
            }
        }
    }

    fn drag_to(&mut self, ui: &egui::Ui, delta: egui::Vec2, p: Point, zoom: f32) {
        let keep = ui.input(|i| i.modifiers.shift);
        match &mut self.drag {
            Some(Drag::Pan) => self.pan += delta,
            Some(Drag::Move { from, original }) => {
                let mut by = sub(p, *from);
                let moving: Vec<usize> = original.iter().map(|(i, _)| *i).collect();
                let around = union(original.iter().filter_map(|(_, s)| s.bounds()));
                self.guides = [None; 2];
                if let (Some((a, b)), true) = (around, self.snapping) {
                    let at = (add(a, by), add(b, by));
                    let (fix, guides) = self.doc.snap(at, &moving, 6.0 / zoom);
                    by = add(by, fix);
                    self.guides = guides;
                }
                for (i, shape) in original {
                    if let Some(target) = self.doc.shapes.get_mut(*i) {
                        *target = shape.clone();
                        target.translate(by);
                    }
                }
            }
            Some(Drag::Scale { fixed, original }) => {
                let Some((a, b)) = original.bounds() else {
                    return;
                };
                let fixed = *fixed;
                // The corner opposite to the fixed one, before the drag.
                let was = sub(add(a, b), fixed);
                let factor = |axis: usize| {
                    let old = was[axis] - fixed[axis];
                    if old.abs() < 1e-3 {
                        1.0
                    } else {
                        (p[axis] - fixed[axis]) / old
                    }
                };
                let (mut sx, mut sy) = (factor(0), factor(1));
                if keep {
                    let s = sx.abs().max(sy.abs());
                    (sx, sy) = (s * sx.signum(), s * sy.signum());
                }
                let mut shape = original.clone();
                shape.map(|q| {
                    [
                        fixed[0] + (q[0] - fixed[0]) * sx,
                        fixed[1] + (q[1] - fixed[1]) * sy,
                    ]
                });
                if let Some(old) = self.selected.and_then(|i| self.doc.shapes.get_mut(i)) {
                    *old = *shape;
                }
            }
            Some(Drag::Anchor {
                contour,
                node,
                last,
            }) => {
                let by = sub(p, *last);
                *last = p;
                let (c, n) = (*contour, *node);
                if let Some(node) = self.node_mut(c, n) {
                    node.map(|q| add(q, by));
                }
            }
            Some(Drag::Handle {
                contour,
                node,
                after,
            }) => {
                let (c, n, after) = (*contour, *node, *after);
                if let Some(node) = self.node_mut(c, n) {
                    node.set_handle(after, p);
                }
            }
            Some(Drag::Create { from }) => {
                let from = *from;
                let mut to = p;
                if keep {
                    let d = sub(to, from);
                    let side = d[0].abs().max(d[1].abs());
                    to = add(from, [side * d[0].signum(), side * d[1].signum()]);
                }
                let a = [from[0].min(to[0]), from[1].min(to[1])];
                let b = [from[0].max(to[0]), from[1].max(to[1])];
                let contour = self.primitive(a, b);
                if let Some(shape) = self.selected.and_then(|i| self.doc.shapes.get_mut(i)) {
                    shape.contours = vec![contour];
                }
            }
            Some(Drag::Pull) => {
                if let Some(node) = self
                    .drawing
                    .and_then(|i| self.doc.shapes.get_mut(i))
                    .and_then(|s| s.contours.last_mut())
                    .and_then(|c| c.nodes.last_mut())
                {
                    node.after = p;
                    node.before = sub(node.at, sub(p, node.at));
                    node.smooth = true;
                }
            }
            None => {}
        }
    }

    fn release(&mut self) {
        if matches!(self.drag, Some(Drag::Create { .. })) {
            // A drag too small to see leaves nothing behind.
            let tiny = self
                .selected
                .and_then(|i| self.doc.shapes.get(i))
                .and_then(Shape::bounds)
                .is_none_or(|(a, b)| b[0] - a[0] < 1.0 && b[1] - a[1] < 1.0);
            if tiny {
                self.delete();
            }
        }
        self.drag = None;
        self.guides = [None; 2];
    }

    fn node_mut(&mut self, contour: usize, node: usize) -> Option<&mut Node> {
        self.doc
            .shapes
            .get_mut(self.selected?)?
            .contours
            .get_mut(contour)?
            .nodes
            .get_mut(node)
    }

    /// The contour the current shape tool makes inside a box.
    fn primitive(&self, a: Point, b: Point) -> Contour {
        match self.tool {
            Tool::Ellipse => doc::ellipse(a, b),
            Tool::Star => doc::polygon(a, b, self.sides, 0.45),
            Tool::Polygon => doc::polygon(a, b, self.sides, 1.0),
            _ => doc::rectangle(a, b),
        }
    }

    fn overlay(&self, painter: &egui::Painter, visuals: &egui::Visuals, view: View) {
        let accent = visuals.selection.stroke.color;
        let line = Stroke::new(1.0, accent);
        let guide = Stroke::new(1.0, Color32::from_rgb(230, 60, 200));
        let clip = painter.clip_rect();
        if let Some(x) = self.guides[0] {
            painter.vline(view.screen([x, 0.0]).x, clip.y_range(), guide);
        }
        if let Some(y) = self.guides[1] {
            painter.hline(clip.x_range(), view.screen([0.0, y]).y, guide);
        }
        for &i in &self.also {
            if let Some((a, b)) = self.doc.shapes.get(i).and_then(Shape::bounds) {
                painter.rect_stroke(
                    Rect::from_two_pos(view.screen(a), view.screen(b)),
                    0.0,
                    line,
                    egui::StrokeKind::Outside,
                );
            }
        }
        let Some(shape) = self.selected.and_then(|i| self.doc.shapes.get(i)) else {
            return;
        };
        let handle = |p: Pos2, filled: bool, round: bool| {
            let rect = Rect::from_center_size(p, vec2(8.0, 8.0));
            let fill = if filled { accent } else { Color32::WHITE };
            let radius = if round { 4.0 } else { 1.0 };
            painter.rect(rect, radius, fill, line, egui::StrokeKind::Outside);
        };
        if matches!(self.tool, Tool::Node | Tool::Pen) {
            for (c, contour) in shape.contours.iter().enumerate() {
                for [p0, p1, p2, p3] in contour.segments() {
                    painter.add(egui::epaint::CubicBezierShape::from_points_stroke(
                        [p0, p1, p2, p3].map(|p| view.screen(p)),
                        false,
                        Color32::TRANSPARENT,
                        line,
                    ));
                }
                for (n, node) in contour.nodes.iter().enumerate() {
                    let chosen = self.node == Some((c, n));
                    if chosen {
                        for p in [node.before, node.after] {
                            if p != node.at {
                                painter.line_segment([view.screen(node.at), view.screen(p)], line);
                                handle(view.screen(p), false, true);
                            }
                        }
                    }
                    handle(view.screen(node.at), chosen, false);
                }
            }
        } else if let Some((a, b)) = shape.bounds() {
            painter.rect_stroke(
                Rect::from_two_pos(view.screen(a), view.screen(b)),
                0.0,
                line,
                egui::StrokeKind::Outside,
            );
            for corner in corners(a, b) {
                handle(view.screen(corner), false, false);
            }
        }
    }
}
