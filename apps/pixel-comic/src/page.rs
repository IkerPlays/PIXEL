//! Comic pages: panels with pictures and balloons with words.

use pixel_media::pdf;
use pixel_renderer::compose::{ellipse, fill, frame, line, place, polygon, wrap};
use pixel_renderer::{text_width, Raster};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::fmt::Write;

pub const WIDTH: usize = 1000;
pub const HEIGHT: usize = 1500;
const MARGIN: f32 = 40.0;
const GUTTER: f32 = 20.0;
const INK: [u8; 3] = [18, 18, 22];

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Panel {
    pub area: [f32; 4],
    pub picture: String,
    pub zoom: f32,
    pub focus: [f32; 2],
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum Kind {
    #[default]
    Speech,
    Thought,
    Shout,
    Caption,
}

impl Kind {
    pub const ALL: [(Kind, &'static str); 4] = [
        (Kind::Speech, "Speech"),
        (Kind::Thought, "Thought"),
        (Kind::Shout, "Shout"),
        (Kind::Caption, "Caption"),
    ];
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Balloon {
    pub kind: Kind,
    pub area: [f32; 4],
    /// Where the tail points.
    pub tail: [f32; 2],
    pub text: String,
    pub size: f32,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Page {
    pub panels: Vec<Panel>,
    pub balloons: Vec<Balloon>,
}

/// Rows of panels; each number is how many sit side by side.
pub const LAYOUTS: [&[usize]; 6] = [&[1], &[1, 1], &[1, 2], &[2, 2], &[2, 2, 2], &[1, 3, 2]];

pub fn panels(rows: &[usize]) -> Vec<Panel> {
    let height =
        (HEIGHT as f32 - 2.0 * MARGIN - GUTTER * (rows.len() as f32 - 1.0)) / rows.len() as f32;
    rows.iter()
        .enumerate()
        .flat_map(|(r, &count)| {
            let width =
                (WIDTH as f32 - 2.0 * MARGIN - GUTTER * (count as f32 - 1.0)) / count as f32;
            (0..count).map(move |c| Panel {
                area: [
                    MARGIN + c as f32 * (width + GUTTER),
                    MARGIN + r as f32 * (height + GUTTER),
                    width,
                    height,
                ],
                zoom: 1.0,
                ..Panel::default()
            })
        })
        .collect()
}

/// The outline of a balloon, and the shapes of its tail.
fn shapes(balloon: &Balloon, grow: f32) -> Vec<Vec<(f32, f32)>> {
    let [x, y, w, h] = balloon.area;
    let (cx, cy) = (x + w / 2.0, y + h / 2.0);
    let (rx, ry) = (w / 2.0 + grow, h / 2.0 + grow);
    let [tx, ty] = balloon.tail;
    // Two points of the body on each side of the direction of the tail.
    let towards = (ty - cy).atan2(tx - cx);
    let base = |turn: f32| {
        (
            cx + (towards + turn).cos() * rx * 0.6,
            cy + (towards + turn).sin() * ry * 0.6,
        )
    };
    let pointed = vec![base(0.6), (tx, ty), base(-0.6)];
    let outside = ((tx - cx) / rx).hypot((ty - cy) / ry) > 1.0;
    match balloon.kind {
        Kind::Caption => vec![vec![
            (x - grow, y - grow),
            (x + w + grow, y - grow),
            (x + w + grow, y + h + grow),
            (x - grow, y + h + grow),
        ]],
        Kind::Speech => {
            let mut out = vec![ellipse(cx, cy, rx, ry)];
            if outside {
                out.push(pointed);
            }
            out
        }
        Kind::Thought => {
            // A cloud: small circles around an ellipse, then bubbles to the tail.
            let mut out = vec![ellipse(cx, cy, rx * 0.88, ry * 0.88)];
            for i in 0..14 {
                let a = i as f32 / 14.0 * std::f32::consts::TAU;
                out.push(ellipse(
                    cx + a.cos() * w * 0.4,
                    cy + a.sin() * h * 0.4,
                    w * 0.12 + grow,
                    h * 0.12 + grow,
                ));
            }
            if outside {
                for (step, radius) in [(0.72, 14.0), (0.9, 9.0)] {
                    out.push(ellipse(
                        cx + (tx - cx) * step,
                        cy + (ty - cy) * step,
                        radius + grow,
                        radius + grow,
                    ));
                }
            }
            out
        }
        Kind::Shout => {
            let star = (0..32)
                .map(|i| {
                    let a = i as f32 / 32.0 * std::f32::consts::TAU;
                    let reach = if i % 2 == 0 { 1.18 } else { 0.9 };
                    (cx + a.cos() * rx * reach, cy + a.sin() * ry * reach)
                })
                .collect();
            let mut out = vec![star];
            if outside {
                out.push(pointed);
            }
            out
        }
    }
}

/// A line from `a` to `b` reaching `half` to each side, as a polygon.
fn thick(a: (f32, f32), b: (f32, f32), half: f32) -> [(f32, f32); 4] {
    let (dx, dy) = (b.0 - a.0, b.1 - a.1);
    let length = dx.hypot(dy).max(f32::EPSILON);
    let (nx, ny) = (-dy / length * half, dx / length * half);
    [
        (a.0 + nx, a.1 + ny),
        (b.0 + nx, b.1 + ny),
        (b.0 - nx, b.1 - ny),
        (a.0 - nx, a.1 - ny),
    ]
}

fn balloon(out: &mut Raster, balloon: &Balloon) {
    // Ink drawn slightly larger, then paper over it, leaves an even outline
    // around the body and tail together.
    for shape in shapes(balloon, 4.0) {
        polygon(out, &shape, INK);
    }
    let paper = shapes(balloon, 0.0);
    // Growing the body does not widen the sides of a tail, so they are inked
    // apart; the paper then covers their inner half.
    if matches!(balloon.kind, Kind::Speech | Kind::Shout) {
        if let Some(tail) = paper.get(1) {
            for side in tail.windows(2) {
                polygon(out, &thick(side[0], side[1], 4.0), INK);
            }
        }
    }
    for shape in paper {
        polygon(out, &shape, [255; 3]);
    }
    let size = balloon.size.clamp(8.0, 120.0);
    for (text, left, top) in set_text(balloon) {
        line(out, &text, size, left as i64, top as i64, INK);
    }
}

/// Each line of a balloon with where it starts, from the top left of the page.
fn set_text(balloon: &Balloon) -> Vec<(String, f32, f32)> {
    let [x, y, w, h] = balloon.area;
    let size = balloon.size.clamp(8.0, 120.0);
    let inner = if balloon.kind == Kind::Caption {
        w - 24.0
    } else {
        w * 0.72
    };
    let lines = wrap(&balloon.text, size, inner.max(1.0) as usize);
    let step = size * 1.25;
    let top = y + (h - step * lines.len() as f32) / 2.0;
    lines
        .into_iter()
        .enumerate()
        .map(|(i, text)| {
            let left = x + (w - text_width(&text, size) as f32) / 2.0;
            (text, left, top + step * i as f32)
        })
        .collect()
}

/// The words of a page where they are drawn, for a PDF `points` tall.
pub fn text_lines(page: &Page, points: f32) -> Vec<pdf::Line> {
    let scale = points / HEIGHT as f32;
    let balloons = page.balloons.iter();
    balloons
        .flat_map(|b| {
            let size = b.size.clamp(8.0, 120.0);
            set_text(b)
                .into_iter()
                .map(move |(text, left, top)| pdf::Line {
                    x: left * scale,
                    y: points - (top + size * 0.95) * scale,
                    size: size * scale,
                    width: text_width(&text, size) as f32 * scale,
                    text,
                })
        })
        .collect()
}

pub fn render(page: &Page, pictures: &BTreeMap<String, Raster>) -> Raster {
    let mut out = Raster::filled(WIDTH, HEIGHT, [255; 4]);
    for panel in &page.panels {
        let area = panel.area.map(|v| v.round() as i64);
        match pictures.get(&panel.picture) {
            Some(picture) => place(&mut out, picture, area, true, panel.zoom, panel.focus),
            None => fill(
                &mut out,
                area[0],
                area[1],
                area[2],
                area[3],
                [228, 228, 232],
            ),
        }
        frame(&mut out, area[0], area[1], area[2], area[3], 6, INK);
    }
    for b in &page.balloons {
        balloon(&mut out, b);
    }
    out
}

/// The words of the comic in reading order.
pub fn script(pages: &[Page]) -> String {
    let mut out = String::new();
    for (i, page) in pages.iter().enumerate() {
        let _ = writeln!(out, "# {}", i + 1);
        let mut balloons: Vec<&Balloon> = page.balloons.iter().collect();
        // Top to bottom, then left to right.
        balloons.sort_by(|a, b| {
            a.area[1]
                .total_cmp(&b.area[1])
                .then(a.area[0].total_cmp(&b.area[0]))
        });
        for balloon in balloons {
            let kind = Kind::ALL.iter().find(|k| k.0 == balloon.kind);
            let kind = kind.map_or("", |k| k.1);
            let _ = writeln!(out, "[{kind}] {}", balloon.text.replace('\n', " "));
        }
        out.push('\n');
    }
    out
}
