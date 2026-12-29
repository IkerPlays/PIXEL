//! Composing pages: shapes, wrapped text and pictures blended onto a raster.
//! Positions may fall outside the picture; what does is left out.

use crate::{text, text_width, Raster};

/// Blends `color` over one pixel with `alpha` out of 255.
pub fn blend(out: &mut Raster, x: i64, y: i64, color: [u8; 3], alpha: u8) {
    if x < 0 || y < 0 || x >= out.width as i64 || y >= out.height as i64 {
        return;
    }
    let (x, y) = (x as usize, y as usize);
    let mut p = out.pixel(x, y);
    let a = u32::from(alpha);
    for (old, new) in p.iter_mut().zip(color) {
        *old = ((u32::from(new) * a + u32::from(*old) * (255 - a)) / 255) as u8;
    }
    out.set_pixel(x, y, p);
}

pub fn fill(out: &mut Raster, x: i64, y: i64, w: i64, h: i64, color: [u8; 3]) {
    for py in y.max(0)..y.saturating_add(h).min(out.height as i64) {
        for px in x.max(0)..x.saturating_add(w).min(out.width as i64) {
            blend(out, px, py, color, 255);
        }
    }
}

/// A rectangle outline drawn inside the given box.
pub fn frame(out: &mut Raster, x: i64, y: i64, w: i64, h: i64, thick: i64, color: [u8; 3]) {
    fill(out, x, y, w, thick, color);
    fill(out, x, y + h - thick, w, thick, color);
    fill(out, x, y, thick, h, color);
    fill(out, x + w - thick, y, thick, h, color);
}

/// A rectangle with rounded corners.
pub fn round(out: &mut Raster, x: f32, y: f32, w: f32, h: f32, radius: f32, color: [u8; 3]) {
    let r = radius.min(w / 2.0).min(h / 2.0).max(0.0);
    let mut points = Vec::new();
    let corners = [
        (x + w - r, y + r, -0.25),
        (x + w - r, y + h - r, 0.0),
        (x + r, y + h - r, 0.25),
        (x + r, y + r, 0.5),
    ];
    for (cx, cy, turn) in corners {
        for i in 0..=8 {
            let a = (turn + i as f32 / 32.0) * std::f32::consts::TAU;
            points.push((cx + a.cos() * r, cy + a.sin() * r));
        }
    }
    polygon(out, &points, color);
}

/// Fills the closed shape through `points`.
pub fn polygon(out: &mut Raster, points: &[(f32, f32)], color: [u8; 3]) {
    let lowest = points.iter().map(|p| p.1).fold(f32::MAX, f32::min);
    let highest = points.iter().map(|p| p.1).fold(f32::MIN, f32::max);
    let rows = (lowest.floor().max(0.0) as i64)..(highest.ceil().min(out.height as f32) as i64);
    for y in rows {
        let at = y as f32 + 0.5;
        let mut crossings: Vec<f32> = (0..points.len())
            .filter_map(|i| {
                let (a, b) = (points[i], points[(i + 1) % points.len()]);
                ((a.1 > at) != (b.1 > at)).then_some(a.0 + (at - a.1) / (b.1 - a.1) * (b.0 - a.0))
            })
            .collect();
        crossings.sort_by(f32::total_cmp);
        for pair in crossings.chunks_exact(2) {
            let from = (pair[0] - 0.5).ceil().max(0.0) as i64;
            let to = (pair[1] - 0.5).floor().min(out.width as f32) as i64;
            for x in from..=to {
                blend(out, x, y, color, 255);
            }
        }
    }
}

/// The points of an ellipse fitted to a box.
pub fn ellipse(cx: f32, cy: f32, rx: f32, ry: f32) -> Vec<(f32, f32)> {
    (0..72)
        .map(|i| {
            let angle = i as f32 / 72.0 * std::f32::consts::TAU;
            (cx + rx * angle.cos(), cy + ry * angle.sin())
        })
        .collect()
}

/// One line of text with its top left corner at the given point.
pub fn line(out: &mut Raster, content: &str, size: f32, x: i64, y: i64, color: [u8; 3]) {
    let mask = text(content, size);
    for my in 0..mask.height {
        for mx in 0..mask.width {
            let alpha = mask.pixel(mx, my)[3];
            if alpha > 0 {
                blend(out, x + mx as i64, y + my as i64, color, alpha);
            }
        }
    }
}

/// Splits text into lines no wider than `width` at `size`. A word too wide on
/// its own keeps a line to itself.
pub fn wrap(source: &str, size: f32, width: usize) -> Vec<String> {
    let mut lines = Vec::new();
    for paragraph in source.split('\n') {
        let mut current = String::new();
        for word in paragraph.split_whitespace() {
            let candidate = if current.is_empty() {
                word.to_owned()
            } else {
                format!("{current} {word}")
            };
            if !current.is_empty() && text_width(&candidate, size) > width {
                lines.push(std::mem::replace(&mut current, word.to_owned()));
            } else {
                current = candidate;
            }
        }
        lines.push(current);
    }
    lines
}

/// Draws `picture` in the box: all of it, or covering the box and cut to it.
/// `focus`, -1 to 1 on each axis, says which part stays when covering.
pub fn place(
    out: &mut Raster,
    picture: &Raster,
    [x, y, w, h]: [i64; 4],
    cover: bool,
    zoom: f32,
    focus: [f32; 2],
) {
    if w <= 0 || h <= 0 || picture.width == 0 || picture.height == 0 {
        return;
    }
    let across = w as f32 / picture.width as f32;
    let down = h as f32 / picture.height as f32;
    let scale = if cover {
        across.max(down)
    } else {
        across.min(down)
    } * zoom.clamp(0.1, 10.0);
    let dw = ((picture.width as f32 * scale).round() as i64).max(1);
    let dh = ((picture.height as f32 * scale).round() as i64).max(1);
    let shift = |spare: i64, f: f32| (spare as f32 * (f.clamp(-1.0, 1.0) + 1.0) / 2.0) as i64;
    let (ox, oy) = (x + shift(w - dw, focus[0]), y + shift(h - dh, focus[1]));
    for py in oy.max(y).max(0)..(oy + dh).min(y + h).min(out.height as i64) {
        let sy = ((py - oy) * picture.height as i64 / dh).min(picture.height as i64 - 1);
        for px in ox.max(x).max(0)..(ox + dw).min(x + w).min(out.width as i64) {
            let sx = ((px - ox) * picture.width as i64 / dw).min(picture.width as i64 - 1);
            let [r, g, b, a] = picture.pixel(sx as usize, sy as usize);
            blend(out, px, py, [r, g, b], a);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn shapes_clip_and_fill() {
        let mut page = Raster::filled(20, 20, [255; 4]);
        fill(&mut page, -5, -5, 8, 8, [0; 3]);
        assert_eq!(page.pixel(2, 2), [0, 0, 0, 255]);
        assert_eq!(page.pixel(3, 3), [255; 4]);
        polygon(
            &mut page,
            &[(10.0, 10.0), (30.0, 10.0), (10.0, 30.0)],
            [0; 3],
        );
        assert_eq!(page.pixel(11, 11)[0], 0);
        assert_eq!(page.pixel(9, 9)[0], 255);
        let red = Raster::filled(4, 2, [255, 0, 0, 255]);
        place(&mut page, &red, [0, 10, 8, 8], true, 1.0, [0.0; 2]);
        assert_eq!(page.pixel(0, 17), [255, 0, 0, 255]);
        assert_eq!(page.pixel(8, 17), [255; 4]);
    }

    #[test]
    fn text_wraps_by_width_and_keeps_paragraphs() {
        let lines = wrap("one two three four five six\nseven", 40.0, 160);
        assert!(lines.len() > 3);
        assert_eq!(lines.last().unwrap(), "seven");
        assert!(lines.iter().all(|l| text_width(l, 40.0) <= 160));
        assert_eq!(wrap("", 40.0, 100), [""]);
    }
}
