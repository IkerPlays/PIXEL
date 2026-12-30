//! SVG in and out.

use crate::doc::{mix, Contour, Document, Gradient, Node, Point, Shape};
use std::fmt::Write;
use usvg::tiny_skia_path::PathSegment;

const MAX_FILE: usize = 20 * 1024 * 1024;

fn escape(text: &str) -> String {
    text.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('"', "&quot;")
}

fn paint(out: &mut String, name: &str, color: Option<[u8; 4]>) {
    match color {
        Some([r, g, b, a]) => {
            let _ = write!(out, " {name}=\"#{r:02x}{g:02x}{b:02x}\"");
            if a < 255 {
                let _ = write!(out, " {name}-opacity=\"{:.3}\"", f32::from(a) / 255.0);
            }
        }
        None => {
            let _ = write!(out, " {name}=\"none\"");
        }
    }
}

pub fn write(doc: &Document) -> String {
    let (w, h) = (doc.width, doc.height);
    let mut out = format!(
        "<svg xmlns=\"http://www.w3.org/2000/svg\" width=\"{w}\" height=\"{h}\" viewBox=\"0 0 {w} {h}\">\n"
    );
    if let Some([r, g, b]) = doc.background {
        let _ = writeln!(
            out,
            "  <rect width=\"{w}\" height=\"{h}\" fill=\"#{r:02x}{g:02x}{b:02x}\"/>"
        );
    }
    for (index, shape) in doc.shapes.iter().enumerate().filter(|(_, s)| s.visible) {
        let mut d = String::new();
        for contour in &shape.contours {
            let Some(first) = contour.nodes.first() else {
                continue;
            };
            let _ = write!(d, "M{:.2} {:.2}", first.at[0], first.at[1]);
            for [p0, p1, p2, p3] in contour.segments() {
                if p1 == p0 && p2 == p3 {
                    let _ = write!(d, "L{:.2} {:.2}", p3[0], p3[1]);
                } else {
                    let _ = write!(
                        d,
                        "C{:.2} {:.2} {:.2} {:.2} {:.2} {:.2}",
                        p1[0], p1[1], p2[0], p2[1], p3[0], p3[1]
                    );
                }
            }
            if contour.closed {
                d.push('Z');
            }
        }
        let gradient = shape.fill.zip(shape.gradient).zip(shape.gradient_line());
        if let Some(((from, gradient), (a, b))) = gradient {
            let tag = match shape.gradient_circle() {
                Some((c, r)) if gradient.radial => {
                    let _ = write!(
                        out,
                        "  <radialGradient id=\"fill{index}\" gradientUnits=\"userSpaceOnUse\" cx=\"{:.2}\" cy=\"{:.2}\" r=\"{r:.2}\">",
                        c[0], c[1]
                    );
                    "radialGradient"
                }
                _ => {
                    let _ = write!(
                        out,
                        "  <linearGradient id=\"fill{index}\" gradientUnits=\"userSpaceOnUse\" x1=\"{:.2}\" y1=\"{:.2}\" x2=\"{:.2}\" y2=\"{:.2}\">",
                        a[0], a[1], b[0], b[1]
                    );
                    "linearGradient"
                }
            };
            for (at, [r, g, b, alpha]) in [(0, from), (1, gradient.to)] {
                let _ = write!(
                    out,
                    "<stop offset=\"{at}\" stop-color=\"#{r:02x}{g:02x}{b:02x}\" stop-opacity=\"{:.3}\"/>",
                    f32::from(alpha) / 255.0
                );
            }
            let _ = writeln!(out, "</{tag}>");
        }
        let _ = write!(out, "  <path id=\"{}\" d=\"{d}\"", escape(&shape.name));
        if gradient.is_some() {
            let _ = write!(out, " fill=\"url(#fill{index})\"");
        } else {
            paint(&mut out, "fill", shape.fill);
        }
        paint(&mut out, "stroke", shape.stroke);
        if shape.stroke.is_some() {
            let cap = if shape.dash > 0.0 { "butt" } else { "round" };
            let _ = write!(
                out,
                " stroke-width=\"{:.2}\" stroke-linejoin=\"round\" stroke-linecap=\"{cap}\"",
                shape.width
            );
            if shape.dash > 0.0 {
                let _ = write!(out, " stroke-dasharray=\"{0:.2} {0:.2}\"", shape.dash);
            }
        }
        if shape.even_odd {
            out.push_str(" fill-rule=\"evenodd\"");
        }
        out.push_str("/>\n");
    }
    out.push_str("</svg>\n");
    out
}

/// The ends of a gradient as a fill colour and a blend. Stops in between are
/// dropped.
fn blend(paint: &usvg::Paint, opacity: f32, place: usvg::Transform) -> Option<([u8; 4], Gradient)> {
    let (stops, radial, angle) = match paint {
        usvg::Paint::LinearGradient(g) => {
            let mut a = usvg::tiny_skia_path::Point::from_xy(g.x1(), g.y1());
            let mut b = usvg::tiny_skia_path::Point::from_xy(g.x2(), g.y2());
            let place = place.pre_concat(g.transform());
            place.map_point(&mut a);
            place.map_point(&mut b);
            let angle = (b.y - a.y).atan2(b.x - a.x).to_degrees();
            (g.stops(), false, angle)
        }
        usvg::Paint::RadialGradient(g) => (g.stops(), true, 90.0),
        _ => return None,
    };
    let end = |s: &usvg::Stop| {
        let c = s.color();
        let alpha = (s.opacity().get() * opacity).clamp(0.0, 1.0);
        [c.red, c.green, c.blue, (alpha * 255.0).round() as u8]
    };
    let (first, last) = (stops.first()?, stops.last()?);
    Some((
        end(first),
        Gradient {
            to: end(last),
            angle,
            radial,
        },
    ))
}

/// Gradients on outlines and patterns become their first colour, or grey.
fn color(paint: &usvg::Paint, opacity: f32) -> [u8; 4] {
    let stop = |stops: &[usvg::Stop]| {
        stops.first().map_or([128, 128, 128], |s| {
            let c = s.color();
            [c.red, c.green, c.blue]
        })
    };
    let [r, g, b] = match paint {
        usvg::Paint::Color(c) => [c.red, c.green, c.blue],
        usvg::Paint::LinearGradient(g) => stop(g.stops()),
        usvg::Paint::RadialGradient(g) => stop(g.stops()),
        usvg::Paint::Pattern(_) => [128, 128, 128],
    };
    [r, g, b, (opacity.clamp(0.0, 1.0) * 255.0).round() as u8]
}

fn contours(path: &usvg::tiny_skia_path::Path) -> Vec<Contour> {
    let at = |p: usvg::tiny_skia_path::Point| -> Point { [p.x, p.y] };
    let mut out: Vec<Contour> = Vec::new();
    let mut current = Contour::default();
    let push = |current: &mut Contour, out: &mut Vec<Contour>| {
        let mut done = std::mem::take(current);
        // A closing curve repeats the first point.
        if done.closed && done.nodes.len() > 1 {
            let (first, last) = (done.nodes[0], done.nodes[done.nodes.len() - 1]);
            if (first.at[0] - last.at[0]).abs() < 0.01 && (first.at[1] - last.at[1]).abs() < 0.01 {
                done.nodes[0].before = last.before;
                done.nodes.pop();
            }
        }
        if !done.nodes.is_empty() {
            out.push(done);
        }
    };
    for segment in path.segments() {
        let start = current.nodes.last().map_or([0.0; 2], |n| n.at);
        let mut curve = |p1: Point, p2: Point, p3: Point| {
            if let Some(last) = current.nodes.last_mut() {
                last.after = p1;
            }
            let mut node = Node::corner(p3);
            node.before = p2;
            current.nodes.push(node);
        };
        match segment {
            PathSegment::MoveTo(p) => {
                push(&mut current, &mut out);
                current.nodes.push(Node::corner(at(p)));
            }
            PathSegment::LineTo(p) => curve(start, at(p), at(p)),
            PathSegment::QuadTo(c, p) => {
                let (c, p) = (at(c), at(p));
                curve(mix(start, c, 2.0 / 3.0), mix(p, c, 2.0 / 3.0), p);
            }
            PathSegment::CubicTo(a, b, p) => curve(at(a), at(b), at(p)),
            PathSegment::Close => current.closed = true,
        }
    }
    push(&mut current, &mut out);
    out
}

fn collect(group: &usvg::Group, opacity: f32, shapes: &mut Vec<Shape>) {
    let opacity = opacity * group.opacity().get();
    for node in group.children() {
        match node {
            usvg::Node::Group(g) => collect(g, opacity, shapes),
            usvg::Node::Path(path) => {
                let Some(data) = path.data().clone().transform(path.abs_transform()) else {
                    continue;
                };
                let name = if path.id().is_empty() {
                    format!("Path {}", shapes.len() + 1)
                } else {
                    path.id().to_owned()
                };
                let mut shape = Shape::new(name, contours(&data));
                shape.fill = path
                    .fill()
                    .map(|f| color(f.paint(), f.opacity().get() * opacity));
                if let Some(fill) = path.fill() {
                    let opacity = fill.opacity().get() * opacity;
                    if let Some((from, gradient)) =
                        blend(fill.paint(), opacity, path.abs_transform())
                    {
                        shape.fill = Some(from);
                        shape.gradient = Some(gradient);
                    }
                }
                shape.even_odd = path
                    .fill()
                    .is_some_and(|f| f.rule() == usvg::FillRule::EvenOdd);
                shape.stroke = path
                    .stroke()
                    .map(|s| color(s.paint(), s.opacity().get() * opacity));
                let scale = path.abs_transform();
                let scale = (scale.sx * scale.sy - scale.kx * scale.ky).abs().sqrt();
                shape.width = path.stroke().map_or(4.0, |s| s.width().get() * scale);
                // Only even dashes are kept, as long as the first one.
                shape.dash = path
                    .stroke()
                    .and_then(|s| s.dasharray()?.first().copied())
                    .map_or(0.0, |d| d * scale);
                shape.visible = path.is_visible();
                shapes.push(shape);
            }
            // Embedded pictures and live text are not imported.
            usvg::Node::Image(_) | usvg::Node::Text(_) => {}
        }
    }
}

/// Reads an SVG drawing. Its own background, if any, arrives as a shape.
pub fn read(data: &[u8]) -> Result<Document, String> {
    if data.len() > MAX_FILE {
        return Err("the SVG file is too large".into());
    }
    // Files never make the application read other files.
    let mut resolvers = usvg::Resolvers::default();
    resolvers.image_href.resolve_string = Box::new(|_, _, _| None);
    let tree = usvg::Tree::from_data(data, &usvg::Options::default(), &resolvers)
        .map_err(|e| e.to_string())?;
    let size = tree.size();
    let mut doc = Document {
        width: (size.width().round() as u32).max(1),
        height: (size.height().round() as u32).max(1),
        background: None,
        shapes: Vec::new(),
    };
    collect(tree.root(), 1.0, &mut doc.shapes);
    if !doc.valid() {
        return Err("the drawing is too big or complex".into());
    }
    Ok(doc)
}
