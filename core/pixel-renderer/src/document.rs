use crate::raster::{composite, BlendMode, Brush, Raster, Rect};

#[derive(Debug, Clone, PartialEq)]
pub struct Layer {
    /// Stable within a document; used by the undo history.
    pub id: u64,
    pub name: String,
    pub visible: bool,
    pub opacity: f32,
    pub blend: BlendMode,
    pub raster: Raster,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Document {
    pub width: usize,
    pub height: usize,
    /// Bottom layer first.
    pub layers: Vec<Layer>,
    pub active: usize,
    next_id: u64,
}

impl Document {
    pub fn new(width: usize, height: usize) -> Self {
        let size = Raster::new(width, height);
        let mut doc = Self {
            width: size.width,
            height: size.height,
            layers: Vec::new(),
            active: 0,
            next_id: 1,
        };
        doc.add_layer("Layer 1");
        doc
    }

    /// Adds a transparent layer above the active one and selects it.
    pub fn add_layer(&mut self, name: &str) -> &mut Layer {
        let layer = Layer {
            id: self.next_id,
            name: name.to_owned(),
            visible: true,
            opacity: 1.0,
            blend: BlendMode::Normal,
            raster: Raster::new(self.width, self.height),
        };
        self.next_id += 1;
        let at = if self.layers.is_empty() {
            0
        } else {
            self.active + 1
        };
        self.layers.insert(at, layer);
        self.active = at;
        &mut self.layers[at]
    }

    pub fn duplicate_active(&mut self) {
        let mut copy = self.layers[self.active].clone();
        copy.id = self.next_id;
        copy.name.push_str(" copy");
        self.next_id += 1;
        self.active += 1;
        self.layers.insert(self.active, copy);
    }

    /// The last layer cannot be removed.
    pub fn remove_active(&mut self) -> bool {
        if self.layers.len() <= 1 {
            return false;
        }
        self.layers.remove(self.active);
        self.active = self.active.min(self.layers.len() - 1);
        true
    }

    /// Paints the active layer onto the one below and removes it.
    pub fn merge_down(&mut self) -> bool {
        if self.active == 0 || self.active >= self.layers.len() {
            return false;
        }
        let top = self.layers.remove(self.active);
        self.active -= 1;
        if top.visible {
            let below = &mut self.layers[self.active].raster;
            for y in 0..self.height {
                for x in 0..self.width {
                    let i = (y * self.width + x) * 4;
                    composite(
                        &mut below.pixels[i..i + 4],
                        top.raster.pixel(x, y),
                        top.opacity,
                        top.blend,
                    );
                }
            }
        }
        true
    }

    /// Mirrors the active layer left to right, or top to bottom.
    pub fn flip_active(&mut self, horizontal: bool) {
        let (width, height) = (self.width, self.height);
        let Some(layer) = self.layers.get_mut(self.active) else {
            return;
        };
        let pixels = &mut layer.raster.pixels;
        for y in 0..if horizontal { height } else { height / 2 } {
            for x in 0..if horizontal { width / 2 } else { width } {
                let (ox, oy) = if horizontal {
                    (width - 1 - x, y)
                } else {
                    (x, height - 1 - y)
                };
                for c in 0..4 {
                    pixels.swap((y * width + x) * 4 + c, (oy * width + ox) * 4 + c);
                }
            }
        }
    }

    /// Turns the whole canvas a quarter turn.
    pub fn rotate(&mut self, clockwise: bool) {
        let (width, height) = (self.width, self.height);
        for layer in &mut self.layers {
            let mut turned = Raster::new(height, width);
            for y in 0..height {
                for x in 0..width {
                    let (nx, ny) = if clockwise {
                        (height - 1 - y, x)
                    } else {
                        (y, width - 1 - x)
                    };
                    turned.set_pixel(nx, ny, layer.raster.pixel(x, y));
                }
            }
            layer.raster = turned;
        }
        (self.width, self.height) = (height, width);
    }

    /// Mirrors every layer left to right.
    pub fn mirror(&mut self) {
        let active = self.active;
        for index in 0..self.layers.len() {
            self.active = index;
            self.flip_active(true);
        }
        self.active = active;
    }

    /// Moves the active layer up (`+1`) or down (`-1`).
    pub fn move_active(&mut self, delta: isize) {
        let target = self.active as isize + delta;
        if target >= 0 && (target as usize) < self.layers.len() {
            self.layers.swap(self.active, target as usize);
            self.active = target as usize;
        }
    }

    /// Keeps only `area`, which must lie inside the canvas, in every layer.
    pub fn crop(&mut self, area: Rect) {
        let inside = area.x1 <= self.width && area.y1 <= self.height;
        if !inside || area.x0 >= area.x1 || area.y0 >= area.y1 {
            return;
        }
        for layer in &mut self.layers {
            let data = layer.raster.copy_rect(area);
            if let Some(raster) = Raster::from_rgba(area.width(), area.height(), data) {
                layer.raster = raster;
            }
        }
        self.width = area.width();
        self.height = area.height();
    }

    pub fn resize(&mut self, width: usize, height: usize) {
        let size = Raster::new(width, height);
        self.width = size.width;
        self.height = size.height;
        for layer in &mut self.layers {
            let mut next = Raster::new(self.width, self.height);
            next.blit(&layer.raster);
            layer.raster = next;
        }
    }

    /// Composites the visible layers inside `rect` into `out` (same size as the document).
    pub fn flatten_into(&self, out: &mut Raster, rect: Rect) {
        for y in rect.y0..rect.y1 {
            for x in rect.x0..rect.x1 {
                let i = (y * self.width + x) * 4;
                let dst = &mut out.pixels[i..i + 4];
                dst.fill(0);
                for layer in self.layers.iter().filter(|l| l.visible) {
                    let src = layer.raster.pixel(x, y);
                    composite(dst, src, layer.opacity, layer.blend);
                }
            }
        }
    }

    pub fn flatten(&self) -> Raster {
        let mut out = Raster::new(self.width, self.height);
        let all = out.full_rect();
        self.flatten_into(&mut out, all);
        out
    }
}

enum Edit {
    Pixels {
        layer: u64,
        rect: Rect,
        data: Vec<u8>,
    },
    Whole(Box<Document>),
}

impl Edit {
    fn bytes(&self) -> usize {
        match self {
            Edit::Pixels { data, .. } => data.len(),
            Edit::Whole(doc) => doc.layers.len() * doc.width * doc.height * 4,
        }
    }

    /// Applies the edit and returns its inverse.
    fn swap(self, doc: &mut Document) -> Option<Edit> {
        match self {
            Edit::Pixels { layer, rect, data } => {
                let target = doc.layers.iter_mut().find(|l| l.id == layer)?;
                let previous = target.raster.copy_rect(rect);
                target.raster.paste_rect(rect, &data);
                Some(Edit::Pixels {
                    layer,
                    rect,
                    data: previous,
                })
            }
            Edit::Whole(mut other) => {
                std::mem::swap(doc, &mut other);
                Some(Edit::Whole(other))
            }
        }
    }
}

/// Undo/redo with a memory budget.
pub struct History {
    undo: Vec<Edit>,
    redo: Vec<Edit>,
    budget: usize,
    revision: u64,
}

impl Default for History {
    fn default() -> Self {
        Self {
            undo: Vec::new(),
            redo: Vec::new(),
            budget: 256 << 20,
            revision: 0,
        }
    }
}

impl History {
    fn push(&mut self, edit: Edit) {
        self.redo.clear();
        self.revision += 1;
        self.undo.push(edit);
        let mut used: usize = self.undo.iter().map(Edit::bytes).sum();
        while used > self.budget && self.undo.len() > 1 {
            used -= self.undo.remove(0).bytes();
        }
    }

    /// Call before a structural change (layers, size, filters).
    pub fn snapshot(&mut self, doc: &Document) {
        self.push(Edit::Whole(Box::new(doc.clone())));
    }

    /// Changes every time the document is edited, undone or redone.
    pub fn revision(&self) -> u64 {
        self.revision
    }

    pub fn can_undo(&self) -> bool {
        !self.undo.is_empty()
    }
    pub fn can_redo(&self) -> bool {
        !self.redo.is_empty()
    }

    pub fn undo(&mut self, doc: &mut Document) -> bool {
        match self.undo.pop().and_then(|e| e.swap(doc)) {
            Some(inverse) => {
                self.redo.push(inverse);
                self.revision += 1;
                true
            }
            None => false,
        }
    }

    pub fn redo(&mut self, doc: &mut Document) -> bool {
        match self.redo.pop().and_then(|e| e.swap(doc)) {
            Some(inverse) => {
                self.undo.push(inverse);
                self.revision += 1;
                true
            }
            None => false,
        }
    }
}

/// One brush or eraser stroke. Coverage is accumulated in a mask so overlapping
/// dabs of the same stroke do not stack opacity.
pub struct Stroke {
    brush: Brush,
    layer: u64,
    before: Raster,
    mask: Vec<u8>,
    last: Option<(f32, f32, f32)>,
    /// Also paints the reflection across the vertical middle.
    mirror: bool,
    /// Only pixels inside are touched.
    clip: Option<Rect>,
    bounds: Option<Rect>,
}

impl Stroke {
    pub fn begin(doc: &Document, brush: Brush) -> Self {
        let layer = &doc.layers[doc.active];
        Self {
            brush,
            layer: layer.id,
            before: layer.raster.clone(),
            mask: vec![0; doc.width * doc.height],
            last: None,
            mirror: false,
            clip: None,
            bounds: None,
        }
    }

    /// Makes the stroke symmetrical.
    pub fn mirrored(mut self, mirror: bool) -> Self {
        self.mirror = mirror;
        self
    }

    /// Keeps the stroke inside `clip`, as a selection does.
    pub fn clipped(mut self, clip: Option<Rect>) -> Self {
        self.clip = clip;
        self
    }

    /// Extends the stroke to `(x, y)` with `pressure` in 0..=1. Returns the changed area.
    pub fn extend(&mut self, doc: &mut Document, x: f32, y: f32, pressure: f32) -> Option<Rect> {
        let layer = doc.layers.iter_mut().find(|l| l.id == self.layer)?;
        let (fx, fy, fp) = self.last.unwrap_or((x, y, pressure));
        let distance = (x - fx).hypot(y - fy);
        let step = (self.brush.size * 0.12).max(0.5);
        let count = (distance / step).ceil().max(1.0) as usize;
        let mut dirty: Option<Rect> = None;
        for i in 1..=count {
            let t = i as f32 / count as f32;
            let p = fp + (pressure - fp) * t;
            let radius = (self.brush.size * 0.5 * p.clamp(0.05, 1.0)).max(0.5);
            let (cx, cy) = (fx + (x - fx) * t, fy + (y - fy) * t);
            let other = self.mirror.then_some(layer.raster.width as f32 - cx);
            for x in [Some(cx), other].into_iter().flatten() {
                if let Some(r) = self.dab(&mut layer.raster, x, cy, radius) {
                    dirty = Some(dirty.map_or(r, |d| d.union(r)));
                }
            }
        }
        self.last = Some((x, y, pressure));
        if let Some(d) = dirty {
            self.bounds = Some(self.bounds.map_or(d, |b| b.union(d)));
        }
        dirty
    }

    fn dab(&mut self, target: &mut Raster, cx: f32, cy: f32, radius: f32) -> Option<Rect> {
        let reach = radius + 1.0;
        let x0 = (cx - reach).floor().max(0.0) as usize;
        let y0 = (cy - reach).floor().max(0.0) as usize;
        let x1 = ((cx + reach).ceil().max(0.0) as usize).min(target.width);
        let y1 = ((cy + reach).ceil().max(0.0) as usize).min(target.height);
        let (x0, y0, x1, y1) = match self.clip {
            Some(c) => (x0.max(c.x0), y0.max(c.y0), x1.min(c.x1), y1.min(c.y1)),
            None => (x0, y0, x1, y1),
        };
        if x0 >= x1 || y0 >= y1 {
            return None;
        }
        // Width of the soft edge: at least one pixel for antialiasing.
        let soft = (radius * (1.0 - self.brush.hardness)).max(1.0);
        for y in y0..y1 {
            for x in x0..x1 {
                let d = (x as f32 + 0.5 - cx).hypot(y as f32 + 0.5 - cy);
                let coverage = ((radius + 0.5 - d) / soft).clamp(0.0, 1.0);
                let value = (coverage * 255.0) as u8;
                let m = &mut self.mask[y * target.width + x];
                if value <= *m {
                    continue;
                }
                *m = value;
                let amount = value as f32 / 255.0 * self.brush.opacity;
                let mut px = self.before.pixel(x, y);
                if self.brush.eraser {
                    px[3] = (px[3] as f32 * (1.0 - amount) + 0.5) as u8;
                } else {
                    composite(&mut px, self.brush.color, amount, BlendMode::Normal);
                }
                target.set_pixel(x, y, px);
            }
        }
        Some(Rect { x0, y0, x1, y1 })
    }

    /// Ends the stroke and records it for undo.
    pub fn finish(self, history: &mut History) {
        if let Some(rect) = self.bounds {
            history.push(Edit::Pixels {
                layer: self.layer,
                rect,
                data: self.before.copy_rect(rect),
            });
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_quarter_turn_swaps_the_sides_and_undoes() {
        let mut doc = Document::new(5, 3);
        doc.layers[0].raster.set_pixel(0, 0, [1, 2, 3, 255]);
        doc.rotate(true);
        assert_eq!((doc.width, doc.height), (3, 5));
        assert_eq!(doc.layers[0].raster.pixel(2, 0), [1, 2, 3, 255]);
        doc.rotate(false);
        assert_eq!(doc.layers[0].raster.pixel(0, 0), [1, 2, 3, 255]);
    }

    #[test]
    fn flipping_moves_pixels_to_the_other_side() {
        let mut doc = Document::new(5, 4);
        doc.layers[0].raster.set_pixel(0, 0, [9, 8, 7, 255]);
        doc.flip_active(true);
        assert_eq!(doc.layers[0].raster.pixel(4, 0), [9, 8, 7, 255]);
        doc.flip_active(false);
        assert_eq!(doc.layers[0].raster.pixel(4, 3), [9, 8, 7, 255]);
    }

    #[test]
    fn mirrored_strokes_and_merging() {
        let mut doc = Document::new(40, 20);
        let mut history = History::default();
        doc.add_layer("top");
        let mut stroke = Stroke::begin(&doc, Brush::default()).mirrored(true);
        stroke.extend(&mut doc, 5.0, 10.0, 1.0);
        stroke.finish(&mut history);
        let painted = |d: &Document, x| d.layers[d.active].raster.pixel(x, 10)[3] > 200;
        assert!(painted(&doc, 5) && painted(&doc, 34) && !painted(&doc, 20));
        assert!(doc.merge_down() && !doc.merge_down());
        assert_eq!(doc.layers.len(), 1);
        assert!(painted(&doc, 34));
        history.undo(&mut doc);
    }

    #[test]
    fn draw_erase_undo_redo() {
        let mut doc = Document::new(64, 64);
        let mut history = History::default();
        let empty = doc.clone();
        let mut stroke = Stroke::begin(&doc, Brush::default());
        stroke.extend(&mut doc, 10.0, 32.0, 1.0);
        stroke.extend(&mut doc, 50.0, 32.0, 1.0);
        stroke.finish(&mut history);
        let drawn = doc.clone();
        assert_eq!(doc.flatten().pixel(30, 32), [20, 20, 24, 255]);

        let eraser = Brush {
            eraser: true,
            ..Brush::default()
        };
        let mut stroke = Stroke::begin(&doc, eraser);
        stroke.extend(&mut doc, 30.0, 32.0, 1.0);
        stroke.finish(&mut history);
        assert_eq!(doc.flatten().pixel(30, 32)[3], 0);

        assert!(history.undo(&mut doc));
        assert_eq!(doc, drawn);
        assert!(history.undo(&mut doc));
        assert_eq!(doc, empty);
        assert!(history.redo(&mut doc));
        assert_eq!(doc, drawn);
    }

    #[test]
    fn layers_and_resize() {
        let mut doc = Document::new(8, 8);
        let mut history = History::default();
        history.snapshot(&doc);
        doc.add_layer("top").raster = Raster::filled(8, 8, [255, 0, 0, 255]);
        assert_eq!(doc.flatten().pixel(0, 0), [255, 0, 0, 255]);
        doc.layers[1].visible = false;
        assert_eq!(doc.flatten().pixel(0, 0), [0, 0, 0, 0]);
        doc.resize(16, 4);
        assert_eq!((doc.width, doc.layers[1].raster.pixels.len()), (16, 256));
        assert!(doc.remove_active());
        assert!(!doc.remove_active());
        assert!(history.undo(&mut doc));
        assert_eq!((doc.width, doc.height, doc.layers.len()), (8, 8, 1));
    }

    #[test]
    fn multiply_blend() {
        let mut doc = Document::new(2, 2);
        doc.layers[0].raster = Raster::filled(2, 2, [200, 100, 0, 255]);
        let top = doc.add_layer("m");
        top.blend = BlendMode::Multiply;
        top.raster = Raster::filled(2, 2, [128, 128, 128, 255]);
        assert_eq!(doc.flatten().pixel(0, 0), [100, 50, 0, 255]);
    }
}
