//! Slides and how they are drawn. The screen and the exported pages use the same
//! drawing, so what is shown is what comes out.

use pixel_renderer::{text, Raster};
use serde::{Deserialize, Serialize};

pub const WIDTH: usize = 1280;
pub const HEIGHT: usize = 720;

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum Layout {
    Title,
    #[default]
    Content,
    Picture,
    Chart,
}

impl Layout {
    pub const ALL: [(Layout, &'static str); 4] = [
        (Layout::Title, "Title slide"),
        (Layout::Content, "Text"),
        (Layout::Picture, "Picture"),
        (Layout::Chart, "Chart"),
    ];
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Slide {
    pub layout: Layout,
    pub title: String,
    /// Lines of text; those starting with `- ` are bullets. For charts, one
    /// `label: number` per line.
    pub body: String,
    /// Name of a picture in the deck.
    pub picture: String,
    /// Only shown to the speaker.
    pub notes: String,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum Theme {
    #[default]
    Night,
    Paper,
    Ocean,
    Sunset,
}

impl Theme {
    pub const ALL: [(Theme, &'static str); 4] = [
        (Theme::Night, "Night"),
        (Theme::Paper, "Paper"),
        (Theme::Ocean, "Ocean"),
        (Theme::Sunset, "Sunset"),
    ];

    /// Top and bottom of the background, text and accent.
    pub fn colors(self) -> [[u8; 3]; 4] {
        match self {
            Theme::Night => [[22, 23, 34], [12, 12, 18], [240, 240, 246], [130, 110, 250]],
            Theme::Paper => [
                [252, 250, 245],
                [240, 236, 226],
                [30, 30, 36],
                [200, 80, 50],
            ],
            Theme::Ocean => [[14, 60, 96], [6, 28, 52], [235, 248, 255], [70, 200, 220]],
            Theme::Sunset => [
                [120, 40, 90],
                [220, 100, 60],
                [255, 246, 236],
                [255, 208, 90],
            ],
        }
    }
}

/// Blends `color` over the pixel with `alpha` out of 255.
fn blend(out: &mut Raster, x: usize, y: usize, color: [u8; 3], alpha: u8) {
    if x >= out.width || y >= out.height {
        return;
    }
    let mut p = out.pixel(x, y);
    let a = u32::from(alpha);
    for (old, new) in p.iter_mut().zip(color) {
        *old = ((u32::from(new) * a + u32::from(*old) * (255 - a)) / 255) as u8;
    }
    out.set_pixel(x, y, p);
}

fn fill(out: &mut Raster, x: usize, y: usize, w: usize, h: usize, color: [u8; 3]) {
    for py in y..(y + h).min(out.height) {
        for px in x..(x + w).min(out.width) {
            blend(out, px, py, color, 255);
        }
    }
}

/// Splits text into lines no wider than `width` at `size`.
pub fn wrap(source: &str, size: f32, width: usize) -> Vec<String> {
    let mut lines = Vec::new();
    let mut line = String::new();
    for word in source.split_whitespace() {
        let candidate = if line.is_empty() {
            word.to_owned()
        } else {
            format!("{line} {word}")
        };
        if !line.is_empty() && text(&candidate, size).width > width {
            lines.push(std::mem::replace(&mut line, word.to_owned()));
        } else {
            line = candidate;
        }
    }
    lines.push(line);
    lines
}

fn stamp(out: &mut Raster, content: &str, size: f32, x: usize, y: usize, color: [u8; 3]) {
    let mask = text(content, size);
    for my in 0..mask.height {
        for mx in 0..mask.width {
            let alpha = mask.pixel(mx, my)[3];
            if alpha > 0 {
                blend(out, x + mx, y + my, color, alpha);
            }
        }
    }
}

/// Writes wrapped lines from `y` down and returns where the next one would go.
/// Lines that would fall below `bottom` are left out.
#[allow(clippy::too_many_arguments)]
fn paragraph(
    out: &mut Raster,
    content: &str,
    size: f32,
    x: usize,
    mut y: usize,
    width: usize,
    bottom: usize,
    color: [u8; 3],
    centred: bool,
) -> usize {
    let step = (size * 1.35) as usize;
    for line in wrap(content, size, width) {
        if y + step > bottom {
            break;
        }
        if !line.is_empty() {
            let at = if centred {
                x + width.saturating_sub(text(&line, size).width) / 2
            } else {
                x
            };
            stamp(out, &line, size, at, y, color);
        }
        y += step;
    }
    y
}

/// `label: number` lines; others are skipped.
pub fn chart_values(body: &str) -> Vec<(String, f32)> {
    body.lines()
        .filter_map(|line| {
            let (label, value) = line.rsplit_once(':')?;
            let value: f32 = value.trim().replace(',', ".").parse().ok()?;
            value.is_finite().then(|| (label.trim().to_owned(), value))
        })
        .take(12)
        .collect()
}

fn body_text(out: &mut Raster, body: &str, width: usize, colors: [[u8; 3]; 4]) {
    let mut y = 210;
    for line in body.lines() {
        let (content, bullet) = match line.strip_prefix("- ") {
            Some(rest) => (rest, true),
            None => (line, false),
        };
        let x = if bullet { 130 } else { 90 };
        if bullet && y + 50 <= 690 {
            fill(out, 96, y + 16, 12, 12, colors[3]);
        }
        y = paragraph(
            out,
            content,
            36.0,
            x,
            y,
            width - (x - 90),
            690,
            colors[2],
            false,
        );
    }
}

fn chart(out: &mut Raster, body: &str, colors: [[u8; 3]; 4]) {
    let values = chart_values(body);
    if values.is_empty() {
        return;
    }
    let top = values
        .iter()
        .map(|v| v.1.abs())
        .fold(f32::MIN_POSITIVE, f32::max);
    let (left, base, height) = (90, 620, 370.0);
    let step = 1100 / values.len();
    for (i, (label, value)) in values.iter().enumerate() {
        let bar = (value.max(0.0) / top * height) as usize;
        let x = left + i * step + step / 6;
        let width = step * 2 / 3;
        fill(out, x, base - bar, width, bar, colors[3]);
        let number = format!("{value}");
        let centre = |content: &str, size: f32| {
            (x + width / 2).saturating_sub(text(content, size).width / 2)
        };
        let at = centre(&number, 26.0);
        stamp(out, &number, 26.0, at, base - bar - 36, colors[2]);
        let mut label = label.clone();
        while !label.is_empty() && text(&label, 24.0).width > step {
            label.pop();
        }
        let at = centre(&label, 24.0);
        stamp(out, &label, 24.0, at, base + 14, colors[2]);
    }
    fill(out, left, base, 1100, 3, colors[2]);
}

/// Fits the picture inside the box, keeping its shape.
fn place(out: &mut Raster, picture: &Raster, x: usize, y: usize, w: usize, h: usize) {
    let scale = (w as f32 / picture.width as f32).min(h as f32 / picture.height as f32);
    let (dw, dh) = (
        ((picture.width as f32 * scale) as usize).max(1),
        ((picture.height as f32 * scale) as usize).max(1),
    );
    let (ox, oy) = (x + (w - dw.min(w)) / 2, y + (h - dh.min(h)) / 2);
    for py in 0..dh {
        for px in 0..dw {
            let [r, g, b, a] = picture.pixel(
                (px * picture.width / dw).min(picture.width - 1),
                (py * picture.height / dh).min(picture.height - 1),
            );
            blend(out, ox + px, oy + py, [r, g, b], a);
        }
    }
}

pub fn render(slide: &Slide, theme: Theme, picture: Option<&Raster>, number: usize) -> Raster {
    let colors = theme.colors();
    let [top, bottom, ink, accent] = colors;
    let mut out = Raster::filled(WIDTH, HEIGHT, [0, 0, 0, 255]);
    for y in 0..HEIGHT {
        let t = y as f32 / HEIGHT as f32;
        let mix = |a: u8, b: u8| (f32::from(a) + (f32::from(b) - f32::from(a)) * t) as u8;
        let row = [
            mix(top[0], bottom[0]),
            mix(top[1], bottom[1]),
            mix(top[2], bottom[2]),
        ];
        fill(&mut out, 0, y, WIDTH, 1, row);
    }
    if slide.layout == Layout::Title {
        let y = paragraph(&mut out, &slide.title, 76.0, 90, 220, 1100, 520, ink, true);
        fill(&mut out, 560, y + 18, 160, 8, accent);
        paragraph(
            &mut out,
            &slide.body,
            34.0,
            90,
            y + 54,
            1100,
            690,
            ink,
            true,
        );
        return out;
    }
    paragraph(&mut out, &slide.title, 52.0, 90, 70, 1100, 160, ink, false);
    fill(&mut out, 90, 160, 110, 7, accent);
    match slide.layout {
        Layout::Chart => chart(&mut out, &slide.body, colors),
        Layout::Picture => {
            body_text(&mut out, &slide.body, 480, colors);
            if let Some(picture) = picture {
                place(&mut out, picture, 620, 200, 580, 470);
            }
        }
        _ => body_text(&mut out, &slide.body, 1100, colors),
    }
    let number = number.to_string();
    stamp(&mut out, &number, 22.0, 1210, 676, accent);
    out
}

/// A PDF with one page for each JPEG picture, all `WIDTH` × `HEIGHT`.
pub fn pdf(pages: &[Vec<u8>]) -> Vec<u8> {
    let mut out = b"%PDF-1.4\n".to_vec();
    let mut offsets = Vec::new();
    let mut object = |out: &mut Vec<u8>, body: &[u8], stream: Option<&[u8]>| {
        offsets.push(out.len());
        out.extend(format!("{} 0 obj\n", offsets.len()).into_bytes());
        out.extend_from_slice(body);
        if let Some(stream) = stream {
            out.extend_from_slice(b"\nstream\n");
            out.extend_from_slice(stream);
            out.extend_from_slice(b"\nendstream");
        }
        out.extend_from_slice(b"\nendobj\n");
    };
    // Objects 1 and 2 are the catalog and the page tree; each page takes three.
    object(&mut out, b"<< /Type /Catalog /Pages 2 0 R >>", None);
    let kids: Vec<String> = (0..pages.len())
        .map(|i| format!("{} 0 R", 3 + i * 3))
        .collect();
    let tree = format!(
        "<< /Type /Pages /Count {} /Kids [{}] >>",
        pages.len(),
        kids.join(" ")
    );
    object(&mut out, tree.as_bytes(), None);
    let (w, h) = (WIDTH * 3 / 4, HEIGHT * 3 / 4);
    for (i, jpeg) in pages.iter().enumerate() {
        let first = 3 + i * 3;
        let page = format!(
            "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 {w} {h}] /Contents {} 0 R \
             /Resources << /XObject << /S {} 0 R >> >> >>",
            first + 1,
            first + 2
        );
        object(&mut out, page.as_bytes(), None);
        let draw = format!("q {w} 0 0 {h} 0 0 cm /S Do Q");
        let length = format!("<< /Length {} >>", draw.len());
        object(&mut out, length.as_bytes(), Some(draw.as_bytes()));
        let image = format!(
            "<< /Type /XObject /Subtype /Image /Width {WIDTH} /Height {HEIGHT} \
             /ColorSpace /DeviceRGB /BitsPerComponent 8 /Filter /DCTDecode /Length {} >>",
            jpeg.len()
        );
        object(&mut out, image.as_bytes(), Some(jpeg));
    }
    let table = out.len();
    let count = offsets.len() + 1;
    out.extend(format!("xref\n0 {count}\n0000000000 65535 f \n").into_bytes());
    for offset in &offsets {
        out.extend(format!("{offset:010} 00000 n \n").into_bytes());
    }
    out.extend(
        format!("trailer\n<< /Size {count} /Root 1 0 R >>\nstartxref\n{table}\n%%EOF\n")
            .into_bytes(),
    );
    out
}
