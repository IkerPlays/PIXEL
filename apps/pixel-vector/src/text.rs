//! Text turned into outlines, so that it can be edited node by node.

use crate::doc::{mix, Contour, Node, Point};
use ab_glyph::{Font, FontRef, OutlineCurve};

const FONT: &[u8] = include_bytes!("../../../shared/fonts/Inter-SemiBold.otf");
const LIMIT: usize = 500;

/// Whether these bytes are a TrueType or OpenType font that can be used.
pub fn usable(font: &[u8]) -> bool {
    FontRef::try_from_slice(font).is_ok_and(|f| f.units_per_em().is_some())
}

/// The contours of `text` with its top left corner at `origin`, in the given
/// font or, without one, in Inter.
pub fn outlines(font: Option<&[u8]>, text: &str, size: f32, origin: Point) -> Vec<Contour> {
    let Ok(font) = FontRef::try_from_slice(font.unwrap_or(FONT)) else {
        return Vec::new();
    };
    let Some(units) = font.units_per_em() else {
        return Vec::new();
    };
    let scale = size / units;
    let ascent = font.ascent_unscaled() * scale;
    let line = (font.height_unscaled() + font.line_gap_unscaled()) * scale;
    let mut contours = Vec::new();
    for (row, part) in text
        .chars()
        .take(LIMIT)
        .collect::<String>()
        .lines()
        .enumerate()
    {
        let mut x = origin[0];
        let y = origin[1] + ascent + row as f32 * line;
        let mut previous = None;
        for c in part.chars() {
            let id = font.glyph_id(c);
            if let Some(previous) = previous {
                x += font.kern_unscaled(previous, id) * scale;
            }
            previous = Some(id);
            if let Some(outline) = font.outline(id) {
                let place = |p: ab_glyph::Point| [x + p.x * scale, y - p.y * scale];
                join(&outline.curves, place, &mut contours);
            }
            x += font.h_advance_unscaled(id) * scale;
        }
    }
    contours
}

/// Chains a glyph's curves into closed contours.
fn join(
    curves: &[OutlineCurve],
    place: impl Fn(ab_glyph::Point) -> Point,
    contours: &mut Vec<Contour>,
) {
    let mut nodes: Vec<Node> = Vec::new();
    let finish = |nodes: &mut Vec<Node>, contours: &mut Vec<Contour>| {
        // The last curve comes back to the first node.
        if nodes.len() > 1 {
            if let (Some(last), Some(first)) = (nodes.last().copied(), nodes.first_mut()) {
                if close(first.at, last.at) {
                    first.before = last.before;
                    nodes.pop();
                }
            }
        }
        if nodes.len() > 1 {
            contours.push(Contour {
                nodes: std::mem::take(nodes),
                closed: true,
            });
        } else {
            nodes.clear();
        }
    };
    for curve in curves {
        let [p0, p1, p2, p3] = match *curve {
            OutlineCurve::Line(a, b) => [place(a), place(a), place(b), place(b)],
            OutlineCurve::Quad(a, c, b) => {
                let (a, c, b) = (place(a), place(c), place(b));
                [a, mix(a, c, 2.0 / 3.0), mix(b, c, 2.0 / 3.0), b]
            }
            OutlineCurve::Cubic(a, c, d, b) => [place(a), place(c), place(d), place(b)],
        };
        if nodes.last().is_none_or(|n| !close(n.at, p0)) {
            finish(&mut nodes, contours);
            nodes.push(Node::corner(p0));
        }
        if let Some(last) = nodes.last_mut() {
            last.after = p1;
        }
        let mut node = Node::corner(p3);
        node.before = p2;
        nodes.push(node);
    }
    finish(&mut nodes, contours);
}

fn close(a: Point, b: Point) -> bool {
    (a[0] - b[0]).abs() < 0.01 && (a[1] - b[1]).abs() < 0.01
}
