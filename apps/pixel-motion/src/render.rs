//! Draws a frame of the scene on the CPU.

use crate::scene::{Kind, Layer, Property, Scene};
use ab_glyph::{Font, FontRef, PxScale, ScaleFont};
use pixel_media::images;
use pixel_renderer::Raster;
use std::collections::HashMap;

const FONT: &[u8] = include_bytes!("../../../shared/fonts/Inter-SemiBold.otf");
const TEXT_LIMIT: usize = 4096;

/// Rendered text and loaded images, kept between frames.
#[derive(Default)]
pub struct Cache {
    text: HashMap<(String, u32), Raster>,
    images: HashMap<std::path::PathBuf, Option<Raster>>,
}

/// White text on transparency; the layer colour is applied when drawing.
fn rasterize(text: &str, size: f32) -> Raster {
    let Ok(font) = FontRef::try_from_slice(FONT) else {
        return Raster::new(1, 1);
    };
    let size = size.clamp(4.0, 600.0);
    let scaled = font.as_scaled(PxScale::from(size));
    let line = scaled.height() + scaled.line_gap();
    let mut glyphs = Vec::new();
    let mut lines: Vec<(usize, f32)> = Vec::new();
    for (row, content) in text.lines().enumerate() {
        let first = glyphs.len();
        let mut x = 0.0;
        let mut previous = None;
        for c in content.chars().take(200) {
            let id = scaled.glyph_id(c);
            if let Some(p) = previous {
                x += scaled.kern(p, id);
            }
            let position = ab_glyph::point(x, row as f32 * line + scaled.ascent());
            glyphs.push(id.with_scale_and_position(size, position));
            x += scaled.h_advance(id);
            previous = Some(id);
        }
        lines.push((glyphs.len() - first, x));
    }
    let width = lines.iter().map(|l| l.1).fold(1.0, f32::max);
    let height = line * lines.len().max(1) as f32;
    let mut out = Raster::new(
        (width.ceil() as usize + 2).min(TEXT_LIMIT),
        (height.ceil() as usize + 2).min(TEXT_LIMIT),
    );
    // Lines are centred under each other.
    let mut index = 0;
    for (count, line_width) in lines {
        let shift = (width - line_width) / 2.0;
        for glyph in &mut glyphs[index..index + count] {
            glyph.position.x += shift;
        }
        index += count;
    }
    for glyph in glyphs {
        let Some(outline) = font.outline_glyph(glyph) else {
            continue;
        };
        let bounds = outline.px_bounds();
        outline.draw(|x, y, coverage| {
            let x = bounds.min.x as i64 + i64::from(x);
            let y = bounds.min.y as i64 + i64::from(y);
            if x >= 0 && y >= 0 && (x as usize) < out.width && (y as usize) < out.height {
                let alpha = (coverage.clamp(0.0, 1.0) * 255.0) as u8;
                let old = out.pixel(x as usize, y as usize)[3];
                out.set_pixel(x as usize, y as usize, [255, 255, 255, old.max(alpha)]);
            }
        });
    }
    out
}

impl Cache {
    fn prepare(&mut self, layer: &Layer) {
        match &layer.kind {
            Kind::Text { text, size } => {
                if self.text.len() > 64 {
                    self.text.clear();
                }
                self.text
                    .entry((text.clone(), size.to_bits()))
                    .or_insert_with(|| rasterize(text, *size));
            }
            Kind::Image { path } => {
                self.images
                    .entry(path.clone())
                    .or_insert_with(|| images::load(path).ok());
            }
            _ => {}
        }
    }

    fn picture(&self, kind: &Kind) -> Option<&Raster> {
        match kind {
            Kind::Text { text, size } => self.text.get(&(text.clone(), size.to_bits())),
            Kind::Image { path } => self.images.get(path)?.as_ref(),
            _ => None,
        }
    }

    /// Unscaled size of a layer in scene pixels.
    pub fn size(&mut self, layer: &Layer) -> (f32, f32) {
        self.prepare(layer);
        match layer.kind {
            Kind::Rectangle { width, height, .. } | Kind::Ellipse { width, height } => {
                (width, height)
            }
            Kind::Polygon { size, .. } => (size, size),
            _ => self
                .picture(&layer.kind)
                .map_or((100.0, 100.0), |r| (r.width as f32, r.height as f32)),
        }
    }
}

/// Position of a scene point in a layer's own coordinates, centred on the layer.
fn to_local(x: f32, y: f32, centre: (f32, f32), scale: f32, degrees: f32) -> (f32, f32) {
    let (sin, cos) = degrees.to_radians().sin_cos();
    let (dx, dy) = (x - centre.0, y - centre.1);
    (
        (dx * cos + dy * sin) / scale,
        (-dx * sin + dy * cos) / scale,
    )
}

/// Signed distance to the outline of a shape, negative inside.
fn distance(kind: &Kind, x: f32, y: f32, half: (f32, f32)) -> f32 {
    match kind {
        Kind::Ellipse { .. } => {
            let (rx, ry) = (half.0.max(0.5), half.1.max(0.5));
            let k = (x / rx).hypot(y / ry);
            (k - 1.0) * rx.min(ry)
        }
        Kind::Rectangle { radius, .. } => {
            let r = radius.clamp(0.0, half.0.min(half.1));
            let (qx, qy) = (x.abs() - half.0 + r, y.abs() - half.1 + r);
            qx.max(0.0).hypot(qy.max(0.0)) + qx.max(qy).min(0.0) - r
        }
        _ => (x.abs() - half.0).max(y.abs() - half.1),
    }
}

/// Corners of a polygon or star centred on the origin, the first one up.
fn corners(size: f32, sides: u32, inner: f32) -> Vec<(f32, f32)> {
    let sides = sides.clamp(3, 24);
    let star = inner < 0.999;
    let count = if star { sides * 2 } else { sides };
    (0..count)
        .map(|i| {
            let angle = i as f32 / count as f32 * std::f32::consts::TAU;
            let radius = size / 2.0
                * if star && i % 2 == 1 {
                    inner.clamp(0.05, 1.0)
                } else {
                    1.0
                };
            (radius * angle.sin(), -radius * angle.cos())
        })
        .collect()
}

/// Signed distance to a closed outline, negative inside.
fn outline_distance(points: &[(f32, f32)], x: f32, y: f32) -> f32 {
    let mut nearest = f32::MAX;
    let mut inside = false;
    for (i, &(ax, ay)) in points.iter().enumerate() {
        let (bx, by) = points[(i + 1) % points.len()];
        let (ex, ey) = (bx - ax, by - ay);
        let t = (((x - ax) * ex + (y - ay) * ey) / (ex * ex + ey * ey).max(1e-6)).clamp(0.0, 1.0);
        nearest = nearest.min((x - ax - ex * t).hypot(y - ay - ey * t));
        if (ay > y) != (by > y) && x < ax + (y - ay) / (by - ay) * ex {
            inside = !inside;
        }
    }
    if inside {
        -nearest
    } else {
        nearest
    }
}

/// Bilinear sample; outside the picture is transparent.
fn sample(r: &Raster, x: f32, y: f32) -> [f32; 4] {
    let (x, y) = (x - 0.5, y - 0.5);
    let (x0, y0) = (x.floor(), y.floor());
    let (fx, fy) = (x - x0, y - y0);
    let mut out = [0.0; 4];
    for (dx, dy, weight) in [
        (0.0, 0.0, (1.0 - fx) * (1.0 - fy)),
        (1.0, 0.0, fx * (1.0 - fy)),
        (0.0, 1.0, (1.0 - fx) * fy),
        (1.0, 1.0, fx * fy),
    ] {
        let (px, py) = (x0 + dx, y0 + dy);
        if px < 0.0 || py < 0.0 || px >= r.width as f32 || py >= r.height as f32 {
            continue;
        }
        let p = r.pixel(px as usize, py as usize);
        let alpha = f32::from(p[3]) / 255.0 * weight;
        for c in 0..3 {
            out[c] += f32::from(p[c]) * alpha;
        }
        out[3] += alpha;
    }
    if out[3] > 0.0 {
        for c in 0..3 {
            out[c] /= out[3];
        }
    }
    out
}

/// Whether the layer covers the scene point `(x, y)` at `time`.
pub fn hit(cache: &mut Cache, scene: &Scene, index: usize, time: f32, x: f32, y: f32) -> bool {
    let layer = &scene.layers[index];
    let (w, h) = cache.size(layer);
    let at = scene.placement(index, time);
    if !layer.visible || at.scale <= 0.001 {
        return false;
    }
    let (u, v) = to_local(x, y, scene.centre(index, time), at.scale, at.degrees);
    let d = match layer.kind {
        Kind::Polygon { size, sides, inner } => {
            outline_distance(&corners(size, sides, inner), u, v)
        }
        _ => distance(&layer.kind, u, v, (w / 2.0, h / 2.0)),
    };
    d <= 6.0 / at.scale
}

fn draw(out: &mut Raster, cache: &mut Cache, scene: &Scene, index: usize, time: f32, zoom: f32) {
    let layer = &scene.layers[index];
    let (w, h) = cache.size(layer);
    let at = scene.placement(index, time);
    let scale = at.scale * zoom;
    let opacity = layer.at(Property::Opacity, time).clamp(0.0, 1.0);
    if !layer.visible || scale <= 0.001 || opacity <= 0.0 {
        return;
    }
    let (cx, cy) = scene.centre(index, time);
    let centre = (cx * zoom, cy * zoom);
    let degrees = at.degrees;
    let outline = match layer.kind {
        Kind::Polygon { size, sides, inner } => corners(size, sides, inner),
        _ => Vec::new(),
    };
    // The circle around the layer bounds the pixels to visit.
    let reach = (w.hypot(h) / 2.0) * scale + 1.0;
    let x0 = (centre.0 - reach).floor().max(0.0) as usize;
    let y0 = (centre.1 - reach).floor().max(0.0) as usize;
    let x1 = ((centre.0 + reach).ceil().max(0.0) as usize).min(out.width);
    let y1 = ((centre.1 + reach).ceil().max(0.0) as usize).min(out.height);
    let picture = cache.picture(&layer.kind);
    let [r, g, b] = layer.color.map(f32::from);
    for y in y0..y1 {
        for x in x0..x1 {
            let (u, v) = to_local(x as f32 + 0.5, y as f32 + 0.5, centre, scale, degrees);
            let (color, coverage) = match &layer.kind {
                Kind::Rectangle { .. } | Kind::Ellipse { .. } => {
                    let d = distance(&layer.kind, u, v, (w / 2.0, h / 2.0)) * scale;
                    ([r, g, b], (0.5 - d).clamp(0.0, 1.0))
                }
                Kind::Polygon { .. } => {
                    let d = outline_distance(&outline, u, v) * scale;
                    ([r, g, b], (0.5 - d).clamp(0.0, 1.0))
                }
                Kind::Text { .. } | Kind::Image { .. } => {
                    let Some(picture) = picture else {
                        return;
                    };
                    let s = sample(picture, u + w / 2.0, v + h / 2.0);
                    let color = match layer.kind {
                        Kind::Text { .. } => [r, g, b],
                        _ => [s[0], s[1], s[2]],
                    };
                    (color, s[3])
                }
            };
            let alpha = coverage * opacity;
            if alpha <= 0.0 {
                continue;
            }
            let i = (y * out.width + x) * 4;
            for c in 0..3 {
                let under = f32::from(out.pixels[i + c]);
                out.pixels[i + c] = (under + (color[c] - under) * alpha + 0.5) as u8;
            }
        }
    }
}

/// Renders the scene at `time`, `width` pixels wide, keeping its proportions.
pub fn frame(scene: &Scene, cache: &mut Cache, time: f32, width: u32) -> Raster {
    let zoom = width as f32 / scene.width as f32;
    let height = (scene.height as f32 * zoom).round().max(1.0) as usize;
    let [r, g, b] = scene.background;
    let mut out = Raster::filled(width.max(1) as usize, height, [r, g, b, 255]);
    for index in 0..scene.layers.len() {
        draw(&mut out, cache, scene, index, time, zoom);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn draws_shapes_and_text_where_they_are() {
        let mut scene = Scene {
            width: 100,
            height: 60,
            background: [0; 3],
            ..Scene::default()
        };
        let kind = Kind::Rectangle {
            width: 20.0,
            height: 10.0,
            radius: 0.0,
        };
        scene
            .layers
            .push(Layer::new("r", kind, [255, 0, 0], 50.0, 30.0));
        let mut cache = Cache::default();
        let f = frame(&scene, &mut cache, 0.0, 100);
        assert_eq!(f.pixel(50, 30), [255, 0, 0, 255]);
        assert_eq!(f.pixel(50, 40), [0, 0, 0, 255]);
        assert!(hit(&mut cache, &scene, 0, 0.0, 55.0, 32.0));
        assert!(!hit(&mut cache, &scene, 0, 0.0, 90.0, 32.0));
        // Turned a quarter, the long side is vertical.
        scene.layers[0].channel_mut(Property::Rotation).value = 90.0;
        assert_eq!(frame(&scene, &mut cache, 0.0, 100).pixel(50, 38)[0], 255);
        let text = Kind::Text {
            text: "Hi".into(),
            size: 40.0,
        };
        scene.layers = vec![Layer::new("t", text, [0, 255, 0], 50.0, 30.0)];
        let drawn = frame(&scene, &mut cache, 0.0, 100);
        assert!(drawn.pixels.chunks_exact(4).any(|p| p[1] > 200));
    }
}
