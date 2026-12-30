//! The drawing: shapes made of cubic Bézier contours.

use serde::{Deserialize, Serialize};

/// Handle length that makes four cubic curves look like a circle.
const KAPPA: f32 = 0.552_284_8;
const MAX_SIDE: u32 = 8192;
const MAX_NODES: usize = 200_000;

pub type Point = [f32; 2];

pub fn add(a: Point, b: Point) -> Point {
    [a[0] + b[0], a[1] + b[1]]
}

pub fn sub(a: Point, b: Point) -> Point {
    [a[0] - b[0], a[1] - b[1]]
}

pub fn mix(a: Point, b: Point, t: f32) -> Point {
    [a[0] + (b[0] - a[0]) * t, a[1] + (b[1] - a[1]) * t]
}

fn length(v: Point) -> f32 {
    v[0].hypot(v[1])
}

/// An anchor and its two control points, all in document coordinates.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Node {
    pub at: Point,
    /// Controls the curve arriving here.
    pub before: Point,
    /// Controls the curve leaving.
    pub after: Point,
    /// The handles stay on one line.
    #[serde(default)]
    pub smooth: bool,
}

impl Node {
    pub fn corner(at: Point) -> Self {
        Self {
            at,
            before: at,
            after: at,
            smooth: false,
        }
    }

    pub fn map(&mut self, f: impl Fn(Point) -> Point) {
        self.at = f(self.at);
        self.before = f(self.before);
        self.after = f(self.after);
    }

    /// Moves one handle; on a smooth node the other one turns with it.
    pub fn set_handle(&mut self, after: bool, to: Point) {
        let at = self.at;
        let (moved, other) = if after {
            (&mut self.after, &mut self.before)
        } else {
            (&mut self.before, &mut self.after)
        };
        *moved = to;
        let direction = sub(to, at);
        let size = length(direction);
        if self.smooth && size > 1e-3 {
            let keep = length(sub(*other, at));
            *other = sub(at, [direction[0] / size * keep, direction[1] / size * keep]);
        }
    }
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Contour {
    pub nodes: Vec<Node>,
    pub closed: bool,
}

impl Contour {
    /// The cubic curves between neighbouring nodes.
    pub fn segments(&self) -> impl Iterator<Item = [Point; 4]> + '_ {
        let n = self.nodes.len();
        let count = if self.closed && n > 1 {
            n
        } else {
            n.saturating_sub(1)
        };
        (0..count).map(move |i| {
            let (a, b) = (self.nodes[i], self.nodes[(i + 1) % n]);
            [a.at, a.after, b.before, b.at]
        })
    }

    /// Adds a node in the middle of the curve after `index`, keeping its shape.
    pub fn split(&mut self, index: usize) -> Option<usize> {
        let [p0, p1, p2, p3] = self.segments().nth(index)?;
        let (a, b, c) = (mix(p0, p1, 0.5), mix(p1, p2, 0.5), mix(p2, p3, 0.5));
        let (d, e) = (mix(a, b, 0.5), mix(b, c, 0.5));
        let straight = p1 == p0 && p2 == p3;
        let middle = mix(d, e, 0.5);
        let next = (index + 1) % self.nodes.len();
        if !straight {
            self.nodes[index].after = a;
            self.nodes[next].before = c;
        }
        let node = if straight {
            Node::corner(middle)
        } else {
            Node {
                at: middle,
                before: d,
                after: e,
                smooth: true,
            }
        };
        self.nodes.insert(index + 1, node);
        Some(index + 1)
    }
}

/// Turns the fill into a blend from its colour to another one.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Gradient {
    pub to: [u8; 4],
    /// Direction in degrees: 0 goes right, 90 goes down.
    pub angle: f32,
    /// Spreads from the centre outwards, ignoring the angle.
    #[serde(default)]
    pub radial: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Shape {
    pub name: String,
    pub contours: Vec<Contour>,
    pub fill: Option<[u8; 4]>,
    #[serde(default)]
    pub gradient: Option<Gradient>,
    pub stroke: Option<[u8; 4]>,
    pub width: f32,
    /// Length of the dashes of the outline, and of the gaps; 0 is a solid line.
    #[serde(default)]
    pub dash: f32,
    /// Overlapping parts cancel out, as some SVG files ask.
    #[serde(default)]
    pub even_odd: bool,
    pub visible: bool,
    /// Shapes with the same number other than 0 are chosen together.
    #[serde(default)]
    pub group: u64,
}

impl Shape {
    pub fn new(name: impl Into<String>, contours: Vec<Contour>) -> Self {
        Self {
            name: name.into(),
            contours,
            fill: Some([90, 140, 255, 255]),
            gradient: None,
            stroke: None,
            width: 4.0,
            dash: 0.0,
            even_odd: false,
            visible: true,
            group: 0,
        }
    }

    pub fn nodes(&self) -> impl Iterator<Item = &Node> {
        self.contours.iter().flat_map(|c| &c.nodes)
    }

    pub fn map(&mut self, f: impl Fn(Point) -> Point + Copy) {
        for node in self.contours.iter_mut().flat_map(|c| &mut c.nodes) {
            node.map(f);
        }
    }

    pub fn path(&self) -> Option<tiny_skia::Path> {
        let mut builder = tiny_skia::PathBuilder::new();
        for contour in &self.contours {
            let Some(first) = contour.nodes.first() else {
                continue;
            };
            builder.move_to(first.at[0], first.at[1]);
            for [p0, p1, p2, p3] in contour.segments() {
                if p1 == p0 && p2 == p3 {
                    builder.line_to(p3[0], p3[1]);
                } else {
                    builder.cubic_to(p1[0], p1[1], p2[0], p2[1], p3[0], p3[1]);
                }
            }
            if contour.closed {
                builder.close();
            }
        }
        builder.finish()
    }

    /// Smallest rectangle around the curves: top left and bottom right.
    pub fn bounds(&self) -> Option<(Point, Point)> {
        let r = self.path()?.compute_tight_bounds()?;
        Some(([r.left(), r.top()], [r.right(), r.bottom()]))
    }

    /// The centre and radius of a radial gradient: it reaches the corners.
    pub fn gradient_circle(&self) -> Option<(Point, f32)> {
        let (a, b) = self.bounds()?;
        let radius = (b[0] - a[0]).hypot(b[1] - a[1]) / 2.0;
        Some((mix(a, b, 0.5), radius))
    }

    /// Where the gradient starts and ends: across the bounds, along its angle.
    pub fn gradient_line(&self) -> Option<(Point, Point)> {
        let angle = self.gradient?.angle.to_radians();
        let (a, b) = self.bounds()?;
        let centre = mix(a, b, 0.5);
        let (sin, cos) = angle.sin_cos();
        // Half the length of the box seen from that direction.
        let reach = ((b[0] - a[0]) * cos.abs() + (b[1] - a[1]) * sin.abs()) / 2.0;
        let step = [cos * reach, sin * reach];
        Some((sub(centre, step), add(centre, step)))
    }

    pub fn translate(&mut self, by: Point) {
        self.map(|p| add(p, by));
    }

    /// Stretches the shape so that its bounds become `to`.
    pub fn fit(&mut self, to: (Point, Point)) {
        let Some(from) = self.bounds() else { return };
        let size = |b: (Point, Point)| sub(b.1, b.0);
        let (old, new) = (size(from), size(to));
        let scale = |old: f32, new: f32| if old > 1e-3 { new / old } else { 1.0 };
        let (sx, sy) = (scale(old[0], new[0]), scale(old[1], new[1]));
        self.map(|p| {
            [
                to.0[0] + (p[0] - from.0[0]) * sx,
                to.0[1] + (p[1] - from.0[1]) * sy,
            ]
        });
    }

    /// Turns the shape around the middle of its bounds.
    pub fn rotate(&mut self, degrees: f32) {
        let Some((a, b)) = self.bounds() else { return };
        let c = mix(a, b, 0.5);
        let (sin, cos) = degrees.to_radians().sin_cos();
        self.map(|p| {
            let d = sub(p, c);
            add(c, [d[0] * cos - d[1] * sin, d[0] * sin + d[1] * cos])
        });
    }

    /// Whether a click at `p` touches the shape, with some slack around lines.
    pub fn hit(&self, p: Point, slack: f32) -> bool {
        let mut winding = 0;
        let mut crossings = 0;
        let mut near = f32::MAX;
        for contour in &self.contours {
            let mut points = Vec::new();
            for [p0, p1, p2, p3] in contour.segments() {
                for i in 0..16 {
                    let t = i as f32 / 16.0;
                    let (a, b, c) = (mix(p0, p1, t), mix(p1, p2, t), mix(p2, p3, t));
                    points.push(mix(mix(a, b, t), mix(b, c, t), t));
                }
                points.push(p3);
            }
            for pair in points.windows(2) {
                near = near.min(distance(p, pair[0], pair[1]));
            }
            // Filling treats every contour as closed.
            for (i, &a) in points.iter().enumerate() {
                let b = points[(i + 1) % points.len()];
                if (a[1] > p[1]) != (b[1] > p[1])
                    && p[0] < a[0] + (p[1] - a[1]) / (b[1] - a[1]) * (b[0] - a[0])
                {
                    crossings += 1;
                    winding += if b[1] > a[1] { 1 } else { -1 };
                }
            }
        }
        let inside = if self.even_odd {
            crossings % 2 == 1
        } else {
            winding != 0
        };
        (self.fill.is_some() && inside)
            || near <= slack + self.stroke.map_or(0.0, |_| self.width / 2.0)
    }
}

/// Distance from a point to a segment.
fn distance(p: Point, a: Point, b: Point) -> f32 {
    let (d, v) = (sub(p, a), sub(b, a));
    let t = ((d[0] * v[0] + d[1] * v[1]) / (v[0] * v[0] + v[1] * v[1]).max(1e-6)).clamp(0.0, 1.0);
    length(sub(d, [v[0] * t, v[1] * t]))
}

fn closed(nodes: Vec<Node>) -> Contour {
    Contour {
        nodes,
        closed: true,
    }
}

pub fn rectangle(a: Point, b: Point) -> Contour {
    closed(
        [a, [b[0], a[1]], b, [a[0], b[1]]]
            .map(Node::corner)
            .to_vec(),
    )
}

pub fn ellipse(a: Point, b: Point) -> Contour {
    let c = mix(a, b, 0.5);
    let (rx, ry) = ((b[0] - a[0]).abs() / 2.0, (b[1] - a[1]).abs() / 2.0);
    let node = |x: f32, y: f32, tx: f32, ty: f32| {
        let at = [c[0] + x * rx, c[1] + y * ry];
        let handle = [tx * rx * KAPPA, ty * ry * KAPPA];
        Node {
            at,
            before: sub(at, handle),
            after: add(at, handle),
            smooth: true,
        }
    };
    closed(vec![
        node(0.0, -1.0, 1.0, 0.0),
        node(1.0, 0.0, 0.0, 1.0),
        node(0.0, 1.0, -1.0, 0.0),
        node(-1.0, 0.0, 0.0, -1.0),
    ])
}

/// A regular polygon filling the box, or a star when `inner` is below one.
pub fn polygon(a: Point, b: Point, sides: u32, inner: f32) -> Contour {
    let c = mix(a, b, 0.5);
    let (rx, ry) = ((b[0] - a[0]).abs() / 2.0, (b[1] - a[1]).abs() / 2.0);
    let star = inner < 0.999;
    let count = sides.clamp(3, 64) * if star { 2 } else { 1 };
    closed(
        (0..count)
            .map(|i| {
                let angle = i as f32 / count as f32 * std::f32::consts::TAU;
                let r = if star && i % 2 == 1 { inner } else { 1.0 };
                Node::corner([c[0] + angle.sin() * rx * r, c[1] - angle.cos() * ry * r])
            })
            .collect(),
    )
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Document {
    pub width: u32,
    pub height: u32,
    pub background: Option<[u8; 3]>,
    /// The first one is at the bottom.
    pub shapes: Vec<Shape>,
}

impl Default for Document {
    fn default() -> Self {
        Self {
            width: 1024,
            height: 1024,
            background: Some([255, 255, 255]),
            shapes: Vec::new(),
        }
    }
}

impl Document {
    /// Guards against damaged files.
    pub fn valid(&self) -> bool {
        let fine = |p: Point| p.iter().all(|v| v.is_finite() && v.abs() < 1e7);
        (1..=MAX_SIDE).contains(&self.width)
            && (1..=MAX_SIDE).contains(&self.height)
            && self.shapes.iter().map(|s| s.nodes().count()).sum::<usize>() <= MAX_NODES
            && self.shapes.iter().all(|s| {
                (0.0..=1e4).contains(&s.width)
                    && s.nodes()
                        .all(|n| fine(n.at) && fine(n.before) && fine(n.after))
            })
    }

    /// How far to move the box `a`–`b` so that an edge or middle of it lines up
    /// with the page or with a shape not being moved, and the lines it lines up
    /// with. Only distances up to `reach` count.
    pub fn snap(
        &self,
        (a, b): (Point, Point),
        moving: &[usize],
        reach: f32,
    ) -> (Point, [Option<f32>; 2]) {
        let page = [self.width as f32, self.height as f32];
        let others: Vec<(Point, Point)> = self
            .shapes
            .iter()
            .enumerate()
            .filter(|(i, s)| s.visible && !moving.contains(i))
            .filter_map(|(_, s)| s.bounds())
            .chain([([0.0; 2], page)])
            .collect();
        let mut by = [0.0; 2];
        let mut guides = [None; 2];
        for axis in 0..2 {
            let mine = [a[axis], (a[axis] + b[axis]) / 2.0, b[axis]];
            let mut best = reach;
            for (c, d) in &others {
                for target in [c[axis], (c[axis] + d[axis]) / 2.0, d[axis]] {
                    for edge in mine {
                        if (target - edge).abs() < best {
                            best = (target - edge).abs();
                            by[axis] = target - edge;
                            guides[axis] = Some(target);
                        }
                    }
                }
            }
        }
        (by, guides)
    }

    /// The topmost visible shape under `p`.
    pub fn pick(&self, p: Point, slack: f32) -> Option<usize> {
        self.shapes
            .iter()
            .rposition(|s| s.visible && s.hit(p, slack))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn snapping_finds_the_page_and_other_shapes() {
        let mut doc = Document::default();
        doc.shapes.push(Shape::new(
            "a",
            vec![rectangle([100.0, 100.0], [200.0, 200.0])],
        ));
        let (by, guides) = doc.snap(([203.0, 509.0], [303.0, 609.0]), &[], 5.0);
        assert_eq!(by, [-3.0, 3.0]);
        assert_eq!(guides, [Some(200.0), Some(512.0)]);
        assert_eq!(
            doc.snap(([350.0, 350.0], [360.0, 360.0]), &[], 5.0).0,
            [0.0; 2]
        );
    }

    #[test]
    fn shapes_are_picked_resized_and_split() {
        let mut s = Shape::new("r", vec![rectangle([10.0, 10.0], [30.0, 20.0])]);
        assert!(s.hit([20.0, 15.0], 1.0) && !s.hit([50.0, 15.0], 1.0));
        s.fit(([0.0, 0.0], [100.0, 100.0]));
        assert_eq!(s.bounds(), Some(([0.0, 0.0], [100.0, 100.0])));
        assert_eq!(s.contours[0].split(3), Some(4));
        assert_eq!(s.contours[0].nodes[4].at, [0.0, 50.0]);
        // Splitting a curve does not change what it covers.
        let mut round = Shape::new("e", vec![ellipse([0.0, 0.0], [100.0, 100.0])]);
        round.contours[0].split(0);
        let (a, b) = round.bounds().unwrap();
        assert!(a[0].abs() < 0.01 && (b[0] - 100.0).abs() < 0.01);
        round.rotate(90.0);
        assert!(round.hit([50.0, 50.0], 0.0));
    }
}
