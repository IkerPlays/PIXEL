//! Drawing the document into pixels.

use crate::doc::Document;
use pixel_renderer::Raster;
use tiny_skia::{
    Color, FillRule, GradientStop, LineCap, LineJoin, LinearGradient, Paint, Pixmap,
    RadialGradient, Rect, SpreadMode, Stroke, Transform,
};

fn paint([r, g, b, a]: [u8; 4]) -> Paint<'static> {
    let mut paint = Paint::default();
    paint.set_color_rgba8(r, g, b, a);
    paint.anti_alias = true;
    paint
}

/// The part of the drawing seen through a `width`×`height` window where the point
/// `(0, 0)` of the document lands on `offset` and units are `scale` pixels long.
pub fn frame(doc: &Document, width: u32, height: u32, scale: f32, offset: [f32; 2]) -> Raster {
    let Some(mut map) = Pixmap::new(width.max(1), height.max(1)) else {
        return Raster::new(1, 1);
    };
    let transform = Transform::from_row(scale, 0.0, 0.0, scale, offset[0], offset[1]);
    if let (Some([r, g, b]), Some(page)) = (
        doc.background,
        Rect::from_xywh(0.0, 0.0, doc.width as f32, doc.height as f32),
    ) {
        let mut fill = paint([r, g, b, 255]);
        fill.shader = tiny_skia::Shader::SolidColor(Color::from_rgba8(r, g, b, 255));
        map.fill_rect(page, &fill, transform, None);
    }
    for shape in doc.shapes.iter().filter(|s| s.visible) {
        let Some(path) = shape.path() else { continue };
        if let Some(color) = shape.fill {
            let rule = if shape.even_odd {
                FillRule::EvenOdd
            } else {
                FillRule::Winding
            };
            let mut fill = paint(color);
            if let (Some(gradient), Some((from, to))) = (shape.gradient, shape.gradient_line()) {
                let stop = |at, [r, g, b, a]: [u8; 4]| {
                    GradientStop::new(at, Color::from_rgba8(r, g, b, a))
                };
                let stops = vec![stop(0.0, color), stop(1.0, gradient.to)];
                let point = |p: [f32; 2]| tiny_skia::Point::from_xy(p[0], p[1]);
                let shader = if gradient.radial {
                    shape.gradient_circle().and_then(|(centre, radius)| {
                        RadialGradient::new(
                            point(centre),
                            0.0,
                            point(centre),
                            radius,
                            stops,
                            SpreadMode::Pad,
                            Transform::identity(),
                        )
                    })
                } else {
                    LinearGradient::new(
                        point(from),
                        point(to),
                        stops,
                        SpreadMode::Pad,
                        Transform::identity(),
                    )
                };
                if let Some(shader) = shader {
                    fill.shader = shader;
                }
            }
            map.fill_path(&path, &fill, rule, transform, None);
        }
        if let (Some(color), true) = (shape.stroke, shape.width > 0.0) {
            let stroke = Stroke {
                width: shape.width,
                line_cap: LineCap::Round,
                line_join: LineJoin::Round,
                ..Stroke::default()
            };
            let mut stroke = stroke;
            if shape.dash > 0.0 {
                // Round ends would close the gaps.
                stroke.line_cap = LineCap::Butt;
                stroke.dash = tiny_skia::StrokeDash::new(vec![shape.dash; 2], 0.0);
            }
            map.stroke_path(&path, &paint(color), &stroke, transform, None);
        }
    }
    let pixels = map
        .pixels()
        .iter()
        .flat_map(|p| {
            let c = p.demultiply();
            [c.red(), c.green(), c.blue(), c.alpha()]
        })
        .collect();
    Raster {
        width: map.width() as usize,
        height: map.height() as usize,
        pixels,
    }
}

/// The whole page at its own size.
pub fn picture(doc: &Document) -> Raster {
    frame(doc, doc.width, doc.height, 1.0, [0.0; 2])
}
