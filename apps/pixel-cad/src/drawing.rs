//! A 2D drawing in millimetres, with y pointing up, and its exchange formats.

use serde::{Deserialize, Serialize};
use std::fmt::Write;

pub type Point = [f32; 2];

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub enum Shape {
    Line {
        a: Point,
        b: Point,
    },
    Rect {
        a: Point,
        b: Point,
    },
    Circle {
        center: Point,
        radius: f32,
    },
    /// Part of a circle: `sweep` degrees counter-clockwise from `start`.
    Arc {
        center: Point,
        radius: f32,
        start: f32,
        sweep: f32,
    },
    /// A measure from `a` to `b`, drawn `offset` to their left.
    Dimension {
        a: Point,
        b: Point,
        offset: f32,
    },
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Entity {
    pub shape: Shape,
    pub layer: usize,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Layer {
    pub name: String,
    pub color: [u8; 3],
    pub visible: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Drawing {
    pub layers: Vec<Layer>,
    pub entities: Vec<Entity>,
}

impl Default for Drawing {
    fn default() -> Self {
        let layer = |name: &str, color| Layer {
            name: name.into(),
            color,
            visible: true,
        };
        Self {
            layers: vec![
                layer("Outline", [230, 232, 240]),
                layer("Details", [90, 190, 255]),
                layer("Dimensions", [255, 196, 80]),
            ],
            entities: Vec::new(),
        }
    }
}

pub fn distance(a: Point, b: Point) -> f32 {
    (b[0] - a[0]).hypot(b[1] - a[1])
}

fn to_segment(p: Point, a: Point, b: Point) -> f32 {
    let d = [b[0] - a[0], b[1] - a[1]];
    let length = d[0] * d[0] + d[1] * d[1];
    let t = if length > 0.0 {
        (((p[0] - a[0]) * d[0] + (p[1] - a[1]) * d[1]) / length).clamp(0.0, 1.0)
    } else {
        0.0
    };
    distance(p, [a[0] + d[0] * t, a[1] + d[1] * t])
}

fn corners(a: Point, b: Point) -> [Point; 4] {
    [a, [b[0], a[1]], b, [a[0], b[1]]]
}

/// Where the dimension line runs, parallel to what it measures.
pub fn dimension_line(a: Point, b: Point, offset: f32) -> (Point, Point) {
    let length = distance(a, b).max(f32::EPSILON);
    let n = [
        -(b[1] - a[1]) / length * offset,
        (b[0] - a[0]) / length * offset,
    ];
    ([a[0] + n[0], a[1] + n[1]], [b[0] + n[0], b[1] + n[1]])
}

/// The two arrowheads of a dimension line from `from` to `to`: tip first,
/// `length` long, smaller on short lines.
pub fn arrows(from: Point, to: Point, length: f32) -> [[Point; 3]; 2] {
    let total = distance(from, to).max(f32::EPSILON);
    let length = length.min(total / 3.0);
    let (ux, uy) = ((to[0] - from[0]) / total, (to[1] - from[1]) / total);
    let head = |tip: Point, way: f32| {
        let back = [tip[0] + ux * length * way, tip[1] + uy * length * way];
        let (nx, ny) = (-uy * length / 5.0, ux * length / 5.0);
        [
            tip,
            [back[0] + nx, back[1] + ny],
            [back[0] - nx, back[1] - ny],
        ]
    };
    [head(from, 1.0), head(to, -1.0)]
}

pub fn label(a: Point, b: Point) -> String {
    let value = format!("{:.2}", distance(a, b));
    value.trim_end_matches('0').trim_end_matches('.').to_owned()
}

/// The angle in degrees at which to write along `a`–`b`, never upside down.
pub fn label_angle(a: Point, b: Point) -> f32 {
    let angle = (b[1] - a[1]).atan2(b[0] - a[0]).to_degrees();
    if angle > 90.0 {
        angle - 180.0
    } else if angle <= -90.0 {
        angle + 180.0
    } else {
        angle
    }
}

impl Shape {
    /// The straight pieces the shape is drawn with; circles have none.
    pub fn segments(&self) -> Vec<(Point, Point)> {
        match *self {
            Shape::Line { a, b } => vec![(a, b)],
            Shape::Rect { a, b } => {
                let c = corners(a, b);
                (0..4).map(|i| (c[i], c[(i + 1) % 4])).collect()
            }
            Shape::Circle { .. } => Vec::new(),
            Shape::Arc {
                center,
                radius,
                start,
                sweep,
            } => {
                // One straight piece for every 5 degrees.
                let count = (sweep.abs() / 5.0).ceil().clamp(1.0, 72.0) as usize;
                let at =
                    |i: usize| on_circle(center, radius, start + sweep * i as f32 / count as f32);
                (0..count).map(|i| (at(i), at(i + 1))).collect()
            }
            Shape::Dimension { a, b, offset } => {
                let (from, to) = dimension_line(a, b, offset);
                vec![(a, from), (b, to), (from, to)]
            }
        }
    }

    pub fn distance(&self, p: Point) -> f32 {
        match *self {
            Shape::Circle { center, radius } => (distance(p, center) - radius).abs(),
            _ => self
                .segments()
                .iter()
                .map(|&(a, b)| to_segment(p, a, b))
                .fold(f32::MAX, f32::min),
        }
    }

    /// Points the cursor sticks to: ends, middles, centres and quadrants.
    pub fn snaps(&self) -> Vec<Point> {
        let middle = |a: Point, b: Point| [(a[0] + b[0]) / 2.0, (a[1] + b[1]) / 2.0];
        match *self {
            Shape::Circle {
                center: c,
                radius: r,
            } => vec![
                c,
                [c[0] + r, c[1]],
                [c[0] - r, c[1]],
                [c[0], c[1] + r],
                [c[0], c[1] - r],
            ],
            Shape::Dimension { a, b, .. } => vec![a, b],
            Shape::Arc {
                center,
                radius,
                start,
                sweep,
            } => [0.0, 0.5, 1.0]
                .map(|part| on_circle(center, radius, start + sweep * part))
                .into_iter()
                .chain([center])
                .collect(),
            _ => self
                .segments()
                .iter()
                .flat_map(|&(a, b)| [a, b, middle(a, b)])
                .collect(),
        }
    }

    /// The point a shape turns and mirrors around.
    pub fn middle(&self) -> Point {
        match *self {
            Shape::Line { a, b } | Shape::Rect { a, b } | Shape::Dimension { a, b, .. } => {
                [(a[0] + b[0]) / 2.0, (a[1] + b[1]) / 2.0]
            }
            Shape::Circle { center, .. } | Shape::Arc { center, .. } => center,
        }
    }

    /// A quarter turn counter-clockwise around `about`.
    pub fn turned(&self, about: Point) -> Shape {
        let turn = |p: Point| [about[0] - (p[1] - about[1]), about[1] + (p[0] - about[0])];
        let mut shape = *self;
        match &mut shape {
            Shape::Line { a, b } | Shape::Rect { a, b } | Shape::Dimension { a, b, .. } => {
                (*a, *b) = (turn(*a), turn(*b));
            }
            Shape::Circle { center, .. } => *center = turn(*center),
            Shape::Arc { center, start, .. } => {
                *center = turn(*center);
                *start = (*start + 90.0).rem_euclid(360.0);
            }
        }
        shape
    }

    /// Its reflection through `about`: left to right, or top to bottom.
    pub fn mirrored(&self, about: Point, left_to_right: bool) -> Shape {
        let axis = usize::from(!left_to_right);
        let flip = |mut p: Point| {
            p[axis] = 2.0 * about[axis] - p[axis];
            p
        };
        let mut shape = *self;
        match &mut shape {
            Shape::Line { a, b } | Shape::Rect { a, b } => (*a, *b) = (flip(*a), flip(*b)),
            Shape::Dimension { a, b, offset } => {
                (*a, *b) = (flip(*a), flip(*b));
                *offset = -*offset;
            }
            Shape::Circle { center, .. } => *center = flip(*center),
            Shape::Arc {
                center,
                start,
                sweep,
                ..
            } => {
                *center = flip(*center);
                // The end becomes the start, as arcs always run the same way.
                let end = *start + *sweep;
                let base = if left_to_right { 180.0 } else { 0.0 };
                *start = (base - end).rem_euclid(360.0);
            }
        }
        shape
    }

    pub fn moved(&self, by: Point) -> Shape {
        let m = |p: Point| [p[0] + by[0], p[1] + by[1]];
        match *self {
            Shape::Line { a, b } => Shape::Line { a: m(a), b: m(b) },
            Shape::Rect { a, b } => Shape::Rect { a: m(a), b: m(b) },
            Shape::Circle { center, radius } => Shape::Circle {
                center: m(center),
                radius,
            },
            Shape::Arc {
                center,
                radius,
                start,
                sweep,
            } => Shape::Arc {
                center: m(center),
                radius,
                start,
                sweep,
            },
            Shape::Dimension { a, b, offset } => Shape::Dimension {
                a: m(a),
                b: m(b),
                offset,
            },
        }
    }
}

impl Drawing {
    pub fn visible(&self) -> impl Iterator<Item = (usize, &Entity)> {
        self.entities
            .iter()
            .enumerate()
            .filter(|(_, e)| self.layers.get(e.layer).is_some_and(|l| l.visible))
    }

    /// The topmost visible entity within `reach` of a point.
    pub fn pick(&self, p: Point, reach: f32) -> Option<usize> {
        self.visible()
            .map(|(i, e)| (i, e.shape.distance(p)))
            .filter(|(_, d)| *d <= reach)
            .min_by(|a, b| a.1.total_cmp(&b.1).then(b.0.cmp(&a.0)))
            .map(|(i, _)| i)
    }

    /// The nearest point of the drawing within `reach`, else of the grid.
    pub fn snap(&self, p: Point, reach: f32, grid: f32) -> Point {
        let near = self
            .visible()
            .flat_map(|(_, e)| e.shape.snaps())
            .filter(|&s| distance(s, p) <= reach)
            .min_by(|&a, &b| distance(a, p).total_cmp(&distance(b, p)));
        match near {
            Some(point) => point,
            None if grid > 0.0 => p.map(|v| (v / grid).round() * grid),
            None => p,
        }
    }

    /// Left, bottom, right and top of what is visible.
    pub fn bounds(&self) -> [f32; 4] {
        let mut b = [f32::MAX, f32::MAX, f32::MIN, f32::MIN];
        for (_, entity) in self.visible() {
            let mut points = match entity.shape {
                // The whole curve, without its centre.
                Shape::Arc { .. } => {
                    let pieces = entity.shape.segments();
                    pieces.into_iter().flat_map(|(a, b)| [a, b]).collect()
                }
                shape => shape.snaps(),
            };
            if let Shape::Dimension { a, b, offset } = entity.shape {
                let (from, to) = dimension_line(a, b, offset);
                points.extend([from, to]);
            }
            for p in points {
                b = [
                    b[0].min(p[0]),
                    b[1].min(p[1]),
                    b[2].max(p[0]),
                    b[3].max(p[1]),
                ];
            }
        }
        if b[0] > b[2] {
            [0.0, 0.0, 100.0, 100.0]
        } else {
            b
        }
    }

    /// SVG at real size.
    pub fn svg(&self) -> String {
        let [left, bottom, right, top] = self.bounds();
        let (x, w, h) = (left - 10.0, right - left + 20.0, top - bottom + 20.0);
        // SVG counts y downwards.
        let y = -top - 10.0;
        let mut out = format!(
            "<svg xmlns=\"http://www.w3.org/2000/svg\" width=\"{w}mm\" height=\"{h}mm\" \
             viewBox=\"{x} {y} {w} {h}\" fill=\"none\" stroke=\"#000\" stroke-width=\"0.35\">\n"
        );
        let line = |out: &mut String, a: Point, b: Point| {
            let _ = writeln!(
                out,
                "<line x1=\"{}\" y1=\"{}\" x2=\"{}\" y2=\"{}\"/>",
                a[0], -a[1], b[0], -b[1]
            );
        };
        for (_, entity) in self.visible() {
            match entity.shape {
                Shape::Circle { center, radius } => {
                    let _ = writeln!(
                        out,
                        "<circle cx=\"{}\" cy=\"{}\" r=\"{radius}\"/>",
                        center[0], -center[1]
                    );
                }
                Shape::Arc {
                    center,
                    radius,
                    start,
                    sweep,
                } => {
                    let from = on_circle(center, radius, start);
                    let to = on_circle(center, radius, start + sweep);
                    // With y downwards, counter-clockwise is SVG's negative direction.
                    let large = u8::from(sweep > 180.0);
                    let _ = writeln!(
                        out,
                        "<path d=\"M {} {} A {radius} {radius} 0 {large} 0 {} {}\"/>",
                        from[0], -from[1], to[0], -to[1]
                    );
                }
                shape => {
                    for (a, b) in shape.segments() {
                        line(&mut out, a, b);
                    }
                    if let Shape::Dimension { a, b, offset } = shape {
                        let (from, to) = dimension_line(a, b, offset);
                        for [p, q, r] in arrows(from, to, 3.0) {
                            let _ = writeln!(
                                out,
                                "<path d=\"M {} {} L {} {} L {} {} Z\" fill=\"#000\" stroke=\"none\"/>",
                                p[0], -p[1], q[0], -q[1], r[0], -r[1]
                            );
                        }
                        let (x, y) = ((from[0] + to[0]) / 2.0, -(from[1] + to[1]) / 2.0);
                        let _ = writeln!(
                            out,
                            "<text transform=\"translate({x} {y}) rotate({})\" y=\"-1.5\" \
                             font-size=\"4\" text-anchor=\"middle\" fill=\"#000\" stroke=\"none\">\
                             {}</text>",
                            // SVG turns clockwise.
                            -label_angle(a, b),
                            label(a, b)
                        );
                    }
                }
            }
        }
        out.push_str("</svg>\n");
        out
    }

    /// ASCII DXF of the R12 kind, which most CAD and cutting programs read.
    pub fn dxf(&self) -> String {
        let mut out = String::from("0\nSECTION\n2\nENTITIES\n");
        for (_, entity) in self.visible() {
            // DXF names cannot hold spaces or punctuation in old readers.
            let layer: String = self.layers[entity.layer]
                .name
                .chars()
                .map(|c| if c.is_ascii_alphanumeric() { c } else { '_' })
                .collect();
            let line = |out: &mut String, a: Point, b: Point| {
                let _ = write!(
                    out,
                    "0\nLINE\n8\n{layer}\n10\n{}\n20\n{}\n11\n{}\n21\n{}\n",
                    a[0], a[1], b[0], b[1]
                );
            };
            match entity.shape {
                Shape::Circle { center, radius } => {
                    let _ = write!(
                        out,
                        "0\nCIRCLE\n8\n{layer}\n10\n{}\n20\n{}\n40\n{radius}\n",
                        center[0], center[1]
                    );
                }
                Shape::Arc {
                    center,
                    radius,
                    start,
                    sweep,
                } => {
                    let _ = write!(
                        out,
                        "0\nARC\n8\n{layer}\n10\n{}\n20\n{}\n40\n{radius}\n50\n{}\n51\n{}\n",
                        center[0],
                        center[1],
                        start.rem_euclid(360.0),
                        (start + sweep).rem_euclid(360.0)
                    );
                }
                shape => {
                    for (a, b) in shape.segments() {
                        line(&mut out, a, b);
                    }
                    if let Shape::Dimension { a, b, offset } = shape {
                        let (from, to) = dimension_line(a, b, offset);
                        let _ = write!(
                            out,
                            "0\nTEXT\n8\n{layer}\n10\n{}\n20\n{}\n40\n4\n50\n{}\n1\n{}\n",
                            (from[0] + to[0]) / 2.0,
                            (from[1] + to[1]) / 2.0 + 1.5,
                            label_angle(a, b),
                            label(a, b)
                        );
                    }
                }
            }
        }
        out.push_str("0\nENDSEC\n0\nEOF\n");
        out
    }
}

fn on_circle(center: Point, radius: f32, degrees: f32) -> Point {
    let angle = degrees.to_radians();
    [
        center[0] + radius * angle.cos(),
        center[1] + radius * angle.sin(),
    ]
}

/// An arc from `start`, turning either way: stored counter-clockwise.
fn arc(center: Point, radius: f32, start: f32, sweep: f32) -> Shape {
    Shape::Arc {
        center,
        radius,
        start: (start + sweep.min(0.0)).rem_euclid(360.0),
        sweep: sweep.abs().min(360.0),
    }
}

/// The arc that goes from `a` to `c` through `b`; `None` when they are in a line.
pub fn arc_through(a: Point, b: Point, c: Point) -> Option<Shape> {
    // The centre, as seen from `a`: equally far from the three points.
    let (bx, by) = (b[0] - a[0], b[1] - a[1]);
    let (cx, cy) = (c[0] - a[0], c[1] - a[1]);
    let area = 2.0 * (bx * cy - by * cx);
    if area.abs() <= 1e-6 * (bx.hypot(by) * cx.hypot(cy)) {
        return None;
    }
    let (b2, c2) = (bx * bx + by * by, cx * cx + cy * cy);
    let center = [
        a[0] + (cy * b2 - by * c2) / area,
        a[1] + (bx * c2 - cx * b2) / area,
    ];
    let angle = |p: Point| (p[1] - center[1]).atan2(p[0] - center[0]).to_degrees();
    let from = angle(a);
    let turn = |p: Point| (angle(p) - from).rem_euclid(360.0);
    let sweep = if turn(b) < turn(c) {
        turn(c)
    } else {
        // `b` lies the other way round.
        turn(c) - 360.0
    };
    Some(arc(center, distance(a, center), from, sweep))
}

/// The pieces between two polyline points. A bulge is the tangent of a quarter
/// of the angle of the arc that joins them; 0 is a straight line.
fn piece(a: Point, b: Point, bulge: f32) -> Shape {
    let (dx, dy) = (b[0] - a[0], b[1] - a[1]);
    if bulge.abs() < 1e-6 || (dx == 0.0 && dy == 0.0) {
        return Shape::Line { a, b };
    }
    // How far the centre lies from the middle of the chord, as a part of it.
    let off = (1.0 - bulge * bulge) / (4.0 * bulge);
    let center = [
        (a[0] + b[0]) / 2.0 - dy * off,
        (a[1] + b[1]) / 2.0 + dx * off,
    ];
    let radius = (a[0] - center[0]).hypot(a[1] - center[1]);
    let start = (a[1] - center[1]).atan2(a[0] - center[0]).to_degrees();
    arc(center, radius, start, 4.0 * bulge.atan().to_degrees())
}

/// The lines, circles, arcs and polylines of an ASCII DXF file, and how many other
/// entities were left out.
pub fn read_dxf(text: &str) -> (Vec<Shape>, usize) {
    let mut lines = text.lines().map(str::trim);
    let mut pairs = Vec::new();
    while let (Some(code), Some(value)) = (lines.next(), lines.next()) {
        if let Ok(code) = code.parse::<i32>() {
            pairs.push((code, value));
        }
    }
    let mut shapes = Vec::new();
    let mut skipped = 0;
    let mut inside = false;
    let mut i = 0;
    while i < pairs.len() {
        let (code, value) = pairs[i];
        i += 1;
        if code == 2 {
            inside = value == "ENTITIES";
        }
        if code != 0 || !inside || value == "ENDSEC" {
            if value == "ENDSEC" {
                inside = false;
            }
            continue;
        }
        let end = pairs[i..]
            .iter()
            .position(|p| p.0 == 0)
            .map_or(pairs.len(), |n| i + n);
        let fields = &pairs[i..end];
        let number = |wanted: i32| {
            fields
                .iter()
                .find(|p| p.0 == wanted)
                .and_then(|p| p.1.parse::<f32>().ok())
                .filter(|v| v.is_finite())
        };
        let point = |x, y| Some([number(x)?, number(y)?]);
        match value {
            "LINE" => match (point(10, 20), point(11, 21)) {
                (Some(a), Some(b)) => shapes.push(Shape::Line { a, b }),
                _ => skipped += 1,
            },
            "CIRCLE" => match (point(10, 20), number(40)) {
                (Some(center), Some(radius)) if radius > 0.0 => {
                    shapes.push(Shape::Circle { center, radius });
                }
                _ => skipped += 1,
            },
            "ARC" => match (point(10, 20), number(40), number(50), number(51)) {
                (Some(center), Some(radius), Some(start), Some(end)) if radius > 0.0 => {
                    let sweep = (end - start).rem_euclid(360.0);
                    shapes.push(arc(center, radius, start, sweep));
                }
                _ => skipped += 1,
            },
            "LWPOLYLINE" => {
                // Each point with the bulge of the piece that starts there.
                let mut points: Vec<(Point, f32)> = Vec::new();
                let mut x = None;
                for &(code, value) in fields {
                    let Ok(v) = value.parse::<f32>() else {
                        continue;
                    };
                    match code {
                        10 => x = Some(v),
                        20 => points.extend(x.take().map(|x| ([x, v], 0.0))),
                        42 => {
                            if let Some(last) = points.last_mut() {
                                last.1 = v.clamp(-100.0, 100.0);
                            }
                        }
                        _ => {}
                    }
                }
                if number(70).is_some_and(|flags| flags as i32 & 1 == 1) {
                    points.extend(points.first().copied());
                }
                shapes.extend(points.windows(2).map(|p| piece(p[0].0, p[1].0, p[0].1)));
            }
            _ => skipped += 1,
        }
        i = end;
    }
    (shapes, skipped)
}
