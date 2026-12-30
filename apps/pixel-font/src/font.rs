//! A font being designed: glyphs made of straight and curved contours, in a box
//! of 1000 units per em with the baseline at zero.

use pixel_core::{Error, Result};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

pub const EM: i16 = 1000;
pub const ASCENDER: i16 = 800;
pub const DESCENDER: i16 = -200;
pub const CAP_HEIGHT: i16 = 700;
pub const X_HEIGHT: i16 = 500;
/// The farthest a point can be from the origin.
pub const LIMIT: i16 = 2000;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct Point {
    pub x: i16,
    pub y: i16,
    /// On the outline, or else the control of a curve.
    pub on: bool,
}

pub type Contour = Vec<Point>;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Glyph {
    /// How far the next letter starts.
    pub width: u16,
    pub contours: Vec<Contour>,
}

impl Default for Glyph {
    fn default() -> Self {
        Self {
            width: 600,
            contours: Vec::new(),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Font {
    pub family: String,
    pub glyphs: BTreeMap<char, Glyph>,
    /// Extra space between two letters, by the pair written together ("AV"), in
    /// font units. Negative brings them closer.
    #[serde(default)]
    pub kerning: BTreeMap<String, i16>,
}

/// The most pairs one font keeps.
pub const MAX_PAIRS: usize = 4000;

/// The characters offered for a new font.
pub const BASIC: &str =
    "ABCDEFGHIJKLMNÑOPQRSTUVWXYZabcdefghijklmnñopqrstuvwxyz0123456789.,:;!?¡¿-'\"()+=/áéíóúüÁÉÍÓÚÜ";

impl Default for Font {
    fn default() -> Self {
        let mut glyphs = BTreeMap::new();
        glyphs.insert(
            ' ',
            Glyph {
                width: 300,
                contours: Vec::new(),
            },
        );
        Self {
            family: "My Font".into(),
            glyphs,
            kerning: BTreeMap::new(),
        }
    }
}

/// The outline as line segments, with curves split into `steps` pieces.
pub fn flatten(contour: &[Point], steps: usize) -> Vec<(f32, f32)> {
    let full = expanded(contour);
    let count = full.len();
    let mut out = Vec::new();
    for (i, point) in full.iter().enumerate() {
        if !point.2 {
            continue;
        }
        out.push((point.0, point.1));
        let next = full[(i + 1) % count];
        if !next.2 {
            let end = full[(i + 2) % count];
            for s in 1..steps {
                let t = s as f32 / steps as f32;
                let u = 1.0 - t;
                out.push((
                    u * u * point.0 + 2.0 * u * t * next.0 + t * t * end.0,
                    u * u * point.1 + 2.0 * u * t * next.1 + t * t * end.1,
                ));
            }
        }
    }
    out
}

/// Adds the on-curve points that TrueType leaves implied between two controls,
/// so that every curve has one control between two ends.
fn expanded(contour: &[Point]) -> Vec<(f32, f32, bool)> {
    let mut out = Vec::new();
    for (i, p) in contour.iter().enumerate() {
        out.push((f32::from(p.x), f32::from(p.y), p.on));
        let next = contour[(i + 1) % contour.len()];
        if !p.on && !next.on {
            out.push((
                (f32::from(p.x) + f32::from(next.x)) / 2.0,
                (f32::from(p.y) + f32::from(next.y)) / 2.0,
                true,
            ));
        }
    }
    out
}

/// Twice the area; positive when the points go counterclockwise.
fn area(shape: &[(f32, f32)]) -> f32 {
    (0..shape.len())
        .map(|i| {
            let (a, b) = (shape[i], shape[(i + 1) % shape.len()]);
            a.0 * b.1 - b.0 * a.1
        })
        .sum()
}

fn inside(shape: &[(f32, f32)], (x, y): (f32, f32)) -> bool {
    let mut odd = false;
    for i in 0..shape.len() {
        let (a, b) = (shape[i], shape[(i + 1) % shape.len()]);
        if (a.1 > y) != (b.1 > y) && x < a.0 + (y - a.1) / (b.1 - a.1) * (b.0 - a.0) {
            odd = !odd;
        }
    }
    odd
}

/// Turns each contour the way TrueType wants it, so that a shape drawn inside
/// another is a hole whichever way it was drawn.
pub fn oriented(contours: &[Contour]) -> Vec<Contour> {
    let shapes: Vec<_> = contours.iter().map(|c| flatten(c, 8)).collect();
    contours
        .iter()
        .enumerate()
        .filter(|(i, _)| shapes[*i].len() >= 3)
        .map(|(i, contour)| {
            let depth = shapes
                .iter()
                .enumerate()
                .filter(|(j, s)| *j != i && inside(s, shapes[i][0]))
                .count();
            // Outlines go clockwise, holes the other way.
            let clockwise = depth % 2 == 0;
            let mut contour = contour.clone();
            if (area(&shapes[i]) < 0.0) != clockwise {
                contour.reverse();
            }
            contour
        })
        .collect()
}

impl Font {
    pub fn kern(&self, left: char, right: char) -> i16 {
        let pair: String = [left, right].iter().collect();
        self.kerning.get(&pair).copied().unwrap_or(0)
    }

    /// Sets the space of a pair; zero forgets it.
    pub fn set_kern(&mut self, left: char, right: char, value: i16) {
        let pair: String = [left, right].iter().collect();
        if value == 0 {
            self.kerning.remove(&pair);
        } else if self.kerning.len() < MAX_PAIRS || self.kerning.contains_key(&pair) {
            self.kerning.insert(pair, value.clamp(-LIMIT, LIMIT));
        }
    }

    pub fn valid(&self) -> bool {
        self.kerning.len() <= MAX_PAIRS
            && self.kerning.keys().all(|k| k.chars().count() == 2)
            && self.glyphs.len() <= 4000
            && self.glyphs.iter().all(|(c, g)| {
                u32::from(*c) < 0xFFFF
                    && g.width <= 4000
                    && g.contours.iter().map(Vec::len).sum::<usize>() <= 4000
                    && g.contours
                        .iter()
                        .flatten()
                        .all(|p| p.x.abs() <= LIMIT && p.y.abs() <= LIMIT)
            })
    }

    /// Takes the outlines of `chars` from a TrueType or OpenType file. Returns
    /// how many were found.
    pub fn import(&mut self, data: &[u8], chars: &str) -> Result<usize> {
        use ab_glyph::{Font as _, FontRef, OutlineCurve};
        let source = FontRef::try_from_slice(data).map_err(|_| Error::msg("not a font file"))?;
        let scale = f32::from(EM) / source.units_per_em().unwrap_or(1000.0);
        let point = |p: ab_glyph::Point, on| Point {
            x: (p.x * scale)
                .round()
                .clamp(f32::from(-LIMIT), f32::from(LIMIT)) as i16,
            y: (p.y * scale)
                .round()
                .clamp(f32::from(-LIMIT), f32::from(LIMIT)) as i16,
            on,
        };
        let mut found = 0;
        for c in chars.chars() {
            let id = source.glyph_id(c);
            if id.0 == 0 {
                continue;
            }
            let mut contours: Vec<Contour> = Vec::new();
            let mut last = None;
            for curve in source.outline(id).map(|o| o.curves).unwrap_or_default() {
                let (start, controls, end) = match curve {
                    OutlineCurve::Line(a, b) => (a, vec![], b),
                    OutlineCurve::Quad(a, c, b) => (a, vec![c], b),
                    // A cubic is close to one quadratic through this control.
                    OutlineCurve::Cubic(a, c, d, b) => {
                        let mix = |i: f32, j: f32, k: f32, l: f32| (3.0 * (j + k) - i - l) / 4.0;
                        let control =
                            ab_glyph::point(mix(a.x, c.x, d.x, b.x), mix(a.y, c.y, d.y, b.y));
                        (a, vec![control], b)
                    }
                };
                if last != Some(start) {
                    contours.push(vec![point(start, true)]);
                }
                if let Some(contour) = contours.last_mut() {
                    contour.extend(controls.into_iter().map(|c| point(c, false)));
                    contour.push(point(end, true));
                }
                last = Some(end);
            }
            for contour in &mut contours {
                if contour.len() > 1 && contour.first() == contour.last() {
                    contour.pop();
                }
            }
            let width = (source.h_advance_unscaled(id) * scale)
                .round()
                .clamp(0.0, 4000.0) as u16;
            self.glyphs.insert(c, Glyph { width, contours });
            found += 1;
        }
        Ok(found)
    }
}
