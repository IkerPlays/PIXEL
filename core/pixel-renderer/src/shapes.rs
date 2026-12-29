//! Fill bucket and geometric shapes.

use crate::{Document, Raster, Rect};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Shape {
    Line,
    Rectangle,
    Ellipse,
}

impl Shape {
    /// The points an outline passes through, from one corner of the drag to the other.
    pub fn outline(self, from: (f32, f32), to: (f32, f32)) -> Vec<(f32, f32)> {
        let ((x0, y0), (x1, y1)) = (from, to);
        match self {
            Shape::Line => vec![from, to],
            Shape::Rectangle => vec![(x0, y0), (x1, y0), (x1, y1), (x0, y1), (x0, y0)],
            Shape::Ellipse => {
                let (cx, cy) = ((x0 + x1) / 2.0, (y0 + y1) / 2.0);
                let (rx, ry) = ((x1 - x0).abs() / 2.0, (y1 - y0).abs() / 2.0);
                (0..=72)
                    .map(|i| {
                        let a = i as f32 / 72.0 * std::f32::consts::TAU;
                        (cx + rx * a.cos(), cy + ry * a.sin())
                    })
                    .collect()
            }
        }
    }
}

/// Colour difference a fill still treats as the same area.
const TOLERANCE: i32 = 32;

fn close(a: [u8; 4], b: [u8; 4]) -> bool {
    // Transparent pixels look alike whatever colour they hide.
    (a[3] == 0 && b[3] == 0)
        || a.iter()
            .zip(b)
            .all(|(&a, b)| (i32::from(a) - i32::from(b)).abs() <= TOLERANCE)
}

/// Fills the area of similar colour around `(x, y)` on the active layer.
pub fn flood_fill(doc: &mut Document, x: usize, y: usize, color: [u8; 4]) -> Option<Rect> {
    flood_fill_within(doc, x, y, color, None)
}

/// A flood fill that does not leave `clip`, as a selection asks.
pub fn flood_fill_within(
    doc: &mut Document,
    x: usize,
    y: usize,
    color: [u8; 4],
    clip: Option<Rect>,
) -> Option<Rect> {
    let active = doc.active;
    let raster: &mut Raster = &mut doc.layers.get_mut(active)?.raster;
    let (w, h) = (raster.width, raster.height);
    let clip = clip.unwrap_or(raster.full_rect());
    let (w, h, left, top) = (w.min(clip.x1), h.min(clip.y1), clip.x0, clip.y0);
    if x < left || y < top || x >= w || y >= h {
        return None;
    }
    let target = raster.pixel(x, y);
    if target == color {
        return None;
    }
    let width = raster.width;
    let mut seen = vec![false; width * h];
    let mut stack = vec![(x, y)];
    seen[y * width + x] = true;
    let mut bounds = Rect {
        x0: x,
        y0: y,
        x1: x + 1,
        y1: y + 1,
    };
    while let Some((x, y)) = stack.pop() {
        raster.set_pixel(x, y, color);
        bounds = bounds.union(Rect {
            x0: x,
            y0: y,
            x1: x + 1,
            y1: y + 1,
        });
        let around = [
            (x.wrapping_sub(1), y),
            (x + 1, y),
            (x, y.wrapping_sub(1)),
            (x, y + 1),
        ];
        for (nx, ny) in around {
            let inside = nx >= left && ny >= top && nx < w && ny < h;
            if inside && !seen[ny * width + nx] && close(raster.pixel(nx, ny), target) {
                seen[ny * width + nx] = true;
                stack.push((nx, ny));
            }
        }
    }
    Some(bounds)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fill_stops_at_other_colours() {
        let mut doc = Document::new(5, 3);
        for y in 0..3 {
            doc.layers[0].raster.set_pixel(2, y, [255, 0, 0, 255]);
        }
        let area = flood_fill(&mut doc, 0, 0, [0, 0, 255, 255]).unwrap();
        assert_eq!((area.width(), area.height()), (2, 3));
        assert_eq!(doc.layers[0].raster.pixel(3, 0)[3], 0);
        assert!(flood_fill(&mut doc, 0, 0, [0, 0, 255, 255]).is_none());
        assert_eq!(Shape::Rectangle.outline((0.0, 0.0), (2.0, 1.0)).len(), 5);
    }
}
