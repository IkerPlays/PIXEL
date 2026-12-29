//! Text as pixels.

use crate::Raster;
use ab_glyph::{Font, FontRef, PxScale, ScaleFont};

const FONT: &[u8] = include_bytes!("../../../shared/fonts/Inter-SemiBold.otf");
const TEXT_LIMIT: usize = 4096;

/// How wide one line would be, without drawing it.
pub fn text_width(line: &str, size: f32) -> usize {
    let Ok(font) = FontRef::try_from_slice(FONT) else {
        return 0;
    };
    let scaled = font.as_scaled(PxScale::from(size.clamp(4.0, 600.0)));
    let mut width = 0.0;
    let mut previous = None;
    for c in line.chars() {
        let id = scaled.glyph_id(c);
        if let Some(p) = previous {
            width += scaled.kern(p, id);
        }
        width += scaled.h_advance(id);
        previous = Some(id);
    }
    width.ceil() as usize
}

/// Centred lines of white text on transparency, to be tinted by the caller.
pub fn text(text: &str, size: f32) -> Raster {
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
