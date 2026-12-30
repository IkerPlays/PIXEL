//! Slides and how they are drawn. The screen and the exported pages use the same
//! drawing, so what is shown is what comes out.

use pixel_media::pdf;
use pixel_renderer::compose::{fill, line, place, wrap};
use pixel_renderer::{text_width, Raster};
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
    Columns,
}

impl Layout {
    pub const ALL: [(Layout, &'static str); 5] = [
        (Layout::Title, "Title slide"),
        (Layout::Content, "Text"),
        (Layout::Picture, "Picture"),
        (Layout::Chart, "Chart"),
        (Layout::Columns, "Two columns"),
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
    seen: &mut Vec<pdf::Line>,
) -> usize {
    let step = (size * 1.35) as usize;
    for text in wrap(content, size, width) {
        if y + step > bottom {
            break;
        }
        if !text.is_empty() {
            let at = if centred {
                x + width.saturating_sub(text_width(&text, size)) / 2
            } else {
                x
            };
            line(out, &text, size, at as i64, y as i64, color);
            // Slide pixels are three quarters of a point in the PDF.
            seen.push(pdf::Line {
                x: at as f32 * 0.75,
                y: (HEIGHT as f32 - y as f32 - size * 0.95) * 0.75,
                size: size * 0.75,
                width: text_width(&text, size) as f32 * 0.75,
                text,
            });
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

/// The two halves of a two column slide: split at a `---` line, or else down the middle.
pub fn columns(body: &str) -> [String; 2] {
    let lines: Vec<&str> = body.lines().collect();
    match lines.iter().position(|l| l.trim() == "---") {
        Some(at) => [lines[..at].join("\n"), lines[at + 1..].join("\n")],
        None => {
            let half = lines.len().div_ceil(2);
            [lines[..half].join("\n"), lines[half..].join("\n")]
        }
    }
}

fn body_text(
    out: &mut Raster,
    body: &str,
    left: usize,
    width: usize,
    colors: [[u8; 3]; 4],
    seen: &mut Vec<pdf::Line>,
) {
    let mut y = 210;
    for line in body.lines() {
        let (content, bullet) = match line.strip_prefix("- ") {
            Some(rest) => (rest, true),
            None => (line, false),
        };
        let x = if bullet { left + 40 } else { left };
        if bullet && y + 50 <= 690 {
            fill(out, left as i64 + 6, y as i64 + 16, 12, 12, colors[3]);
        }
        y = paragraph(
            out,
            content,
            36.0,
            x,
            y,
            width - (x - left),
            690,
            colors[2],
            false,
            seen,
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
        fill(
            out,
            x as i64,
            (base - bar) as i64,
            width as i64,
            bar as i64,
            colors[3],
        );
        let number = format!("{value}");
        let centre = |content: &str, size: f32| {
            (x + width / 2).saturating_sub(text_width(content, size) / 2)
        };
        let at = centre(&number, 26.0);
        line(
            out,
            &number,
            26.0,
            at as i64,
            (base - bar) as i64 - 36,
            colors[2],
        );
        let mut label = label.clone();
        while !label.is_empty() && text_width(&label, 24.0) > step {
            label.pop();
        }
        let at = centre(&label, 24.0);
        line(out, &label, 24.0, at as i64, base as i64 + 14, colors[2]);
    }
    fill(out, left as i64, base as i64, 1100, 3, colors[2]);
}

pub fn render(slide: &Slide, theme: Theme, picture: Option<&Raster>, number: usize) -> Raster {
    draw(slide, theme, picture, number).0
}

/// The slide and where its titles and text are, for the PDF.
pub fn draw(
    slide: &Slide,
    theme: Theme,
    picture: Option<&Raster>,
    number: usize,
) -> (Raster, Vec<pdf::Line>) {
    let mut seen = Vec::new();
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
        fill(&mut out, 0, y as i64, WIDTH as i64, 1, row);
    }
    if slide.layout == Layout::Title {
        let y = paragraph(
            &mut out,
            &slide.title,
            76.0,
            90,
            220,
            1100,
            520,
            ink,
            true,
            &mut seen,
        );
        fill(&mut out, 560, y as i64 + 18, 160, 8, accent);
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
            &mut seen,
        );
        return (out, seen);
    }
    paragraph(
        &mut out,
        &slide.title,
        52.0,
        90,
        70,
        1100,
        160,
        ink,
        false,
        &mut seen,
    );
    fill(&mut out, 90, 160, 110, 7, accent);
    match slide.layout {
        Layout::Chart => chart(&mut out, &slide.body, colors),
        Layout::Picture => {
            body_text(&mut out, &slide.body, 90, 480, colors, &mut seen);
            if let Some(picture) = picture {
                place(
                    &mut out,
                    picture,
                    [620, 200, 580, 470],
                    false,
                    1.0,
                    [0.0; 2],
                );
            }
        }
        Layout::Columns => {
            for (body, left) in columns(&slide.body).iter().zip([90, 670]) {
                body_text(&mut out, body, left, 520, colors, &mut seen);
            }
        }
        _ => body_text(&mut out, &slide.body, 90, 1100, colors, &mut seen),
    }
    let number = number.to_string();
    line(&mut out, &number, 22.0, 1210, 676, accent);
    (out, seen)
}
