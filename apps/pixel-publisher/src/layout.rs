//! Pages with frames, and how text runs through them.

use pixel_media::pdf;
use pixel_renderer::compose::{fill, line, place, wrap};
use pixel_renderer::{text_width, Raster};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

/// Space between columns, in points.
const GUTTER: f32 = 12.0;

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum Paper {
    #[default]
    A4,
    A5,
    Letter,
    Square,
    Poster,
}

impl Paper {
    pub const ALL: [(Paper, &'static str); 5] = [
        (Paper::A4, "A4"),
        (Paper::A5, "A5"),
        (Paper::Letter, "Letter"),
        (Paper::Square, "Square"),
        (Paper::Poster, "Poster"),
    ];

    /// Width and height in points (1/72 inch).
    pub fn points(self) -> (f32, f32) {
        match self {
            Paper::A4 => (595.0, 842.0),
            Paper::A5 => (420.0, 595.0),
            Paper::Letter => (612.0, 792.0),
            Paper::Square => (600.0, 600.0),
            Paper::Poster => (842.0, 1191.0),
        }
    }
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum Align {
    #[default]
    Left,
    Center,
    Right,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum Content {
    Text {
        text: String,
        /// Points.
        size: f32,
        columns: u8,
        align: Align,
        /// Takes what did not fit in the text frame before this one.
        continues: bool,
    },
    Picture {
        name: String,
    },
    Box,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Frame {
    /// Left, top, width and height in points.
    pub area: [f32; 4],
    pub color: [u8; 3],
    pub content: Content,
}

impl Frame {
    pub fn text(area: [f32; 4], text: &str, size: f32) -> Self {
        Frame {
            area,
            color: [24, 24, 30],
            content: Content::Text {
                text: text.into(),
                size,
                columns: 1,
                align: Align::Left,
                continues: false,
            },
        }
    }
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Page {
    pub frames: Vec<Frame>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Publication {
    pub paper: Paper,
    pub numbers: bool,
    pub pages: Vec<Page>,
}

impl Default for Publication {
    fn default() -> Self {
        Self {
            paper: Paper::A4,
            numbers: true,
            pages: vec![Page::default()],
        }
    }
}

/// One line set in its place: text, size in points, position and color.
#[derive(Debug, Clone, PartialEq)]
pub struct Set {
    pub text: String,
    pub size: f32,
    pub x: f32,
    pub y: f32,
    pub color: [u8; 3],
}

/// The lines of every text frame, by page and frame, and what never fitted.
pub struct Flow {
    pub lines: BTreeMap<(usize, usize), Vec<Set>>,
    /// Frames that end a story with text left over.
    pub overflow: Vec<(usize, usize)>,
}

/// Runs the text through the frames in page order.
pub fn flow(publication: &Publication) -> Flow {
    let texts: Vec<(usize, usize, &Frame)> = publication
        .pages
        .iter()
        .enumerate()
        .flat_map(|(p, page)| {
            page.frames
                .iter()
                .enumerate()
                .filter(|(_, f)| matches!(f.content, Content::Text { .. }))
                .map(move |(i, f)| (p, i, f))
        })
        .collect();
    let mut out = Flow {
        lines: BTreeMap::new(),
        overflow: Vec::new(),
    };
    let mut carried = String::new();
    for (index, (page, number, frame)) in texts.iter().enumerate() {
        let Content::Text {
            text,
            size,
            columns,
            align,
            continues,
        } = &frame.content
        else {
            continue;
        };
        let source = if *continues {
            std::mem::take(&mut carried)
        } else {
            carried.clear();
            text.clone()
        };
        let size = size.clamp(4.0, 200.0);
        let columns = usize::from((*columns).clamp(1, 4));
        let [x, y, w, h] = frame.area;
        let column = (w - GUTTER * (columns as f32 - 1.0)) / columns as f32;
        let step = size * 1.35;
        let rows = (h / step).floor().max(0.0) as usize;
        // Measured at ten times the size, for precision with whole pixels.
        // Each line, and whether its paragraph ends with it.
        let mut lines = Vec::new();
        if !source.is_empty() {
            for paragraph in source.split('\n') {
                let width = (column * 10.0).max(1.0) as usize;
                let set = wrap(paragraph, size * 10.0, width);
                let last = set.len() - 1;
                lines.extend(set.into_iter().enumerate().map(|(i, l)| (l, i == last)));
            }
        }
        let fits = lines.len().min(rows * columns);
        let rest = lines.split_off(fits);
        let set = lines
            .into_iter()
            .enumerate()
            .map(|(i, (text, _))| {
                let width = text_width(&text, size * 10.0) as f32 / 10.0;
                let indent = match align {
                    Align::Left => 0.0,
                    Align::Center => (column - width).max(0.0) / 2.0,
                    Align::Right => (column - width).max(0.0),
                };
                Set {
                    text,
                    size,
                    x: x + (i / rows) as f32 * (column + GUTTER) + indent,
                    y: y + (i % rows) as f32 * step,
                    color: frame.color,
                }
            })
            .collect();
        out.lines.insert((*page, *number), set);
        // What is left flows again, so only paragraph ends stay as new lines.
        carried = String::new();
        for (line, ends) in &rest {
            carried.push_str(line);
            carried.push(if *ends { '\n' } else { ' ' });
        }
        carried.pop();
        let goes_on = texts.get(index + 1).is_some_and(|(_, _, next)| {
            matches!(
                next.content,
                Content::Text {
                    continues: true,
                    ..
                }
            )
        });
        if !carried.trim().is_empty() && !goes_on {
            out.overflow.push((*page, *number));
        }
    }
    out
}

/// The text of one page where it is drawn, for the PDF.
pub fn text_lines(publication: &Publication, index: usize, flow: &Flow) -> Vec<pdf::Line> {
    let (_, height) = publication.paper.points();
    let Some(page) = publication.pages.get(index) else {
        return Vec::new();
    };
    (0..page.frames.len())
        .filter_map(|i| flow.lines.get(&(index, i)))
        .flatten()
        .map(|set| pdf::Line {
            text: set.text.clone(),
            x: set.x,
            y: height - set.y - set.size * 0.95,
            size: set.size,
            width: text_width(&set.text, set.size * 10.0) as f32 / 10.0,
        })
        .collect()
}

/// One page at `scale` pixels per point.
pub fn render(
    publication: &Publication,
    index: usize,
    scale: f32,
    pictures: &BTreeMap<String, Raster>,
    flow: &Flow,
) -> Raster {
    let (w, h) = publication.paper.points();
    let px = |v: f32| (v * scale).round() as i64;
    let mut out = Raster::filled(px(w) as usize, px(h) as usize, [255, 255, 255, 255]);
    let Some(page) = publication.pages.get(index) else {
        return out;
    };
    for (i, frame) in page.frames.iter().enumerate() {
        let [x, y, w, h] = frame.area;
        let area = [px(x), px(y), px(w), px(h)];
        match &frame.content {
            Content::Box => fill(&mut out, area[0], area[1], area[2], area[3], frame.color),
            Content::Picture { name } => match pictures.get(name) {
                Some(picture) => place(&mut out, picture, area, true, 1.0, [0.0; 2]),
                None => fill(
                    &mut out,
                    area[0],
                    area[1],
                    area[2],
                    area[3],
                    [220, 220, 226],
                ),
            },
            Content::Text { .. } => {
                for set in flow.lines.get(&(index, i)).into_iter().flatten() {
                    let size = set.size * scale;
                    line(&mut out, &set.text, size, px(set.x), px(set.y), set.color);
                }
            }
        }
    }
    if publication.numbers {
        let number = (index + 1).to_string();
        let size = 10.0 * scale;
        let x = (px(w) - text_width(&number, size) as i64) / 2;
        line(&mut out, &number, size, x, px(h - 28.0), [90, 90, 100]);
    }
    out
}

/// Ready-made first pages.
pub fn template(name: &str) -> Publication {
    let mut publication = Publication::default();
    let title = |text: &str| Frame::text([48.0, 48.0, 499.0, 64.0], text, 40.0);
    match name {
        "Magazine" => {
            let mut body = Frame::text([48.0, 360.0, 499.0, 420.0], "Write your story here.", 11.0);
            if let Content::Text { columns, .. } = &mut body.content {
                *columns = 3;
            }
            publication.pages[0].frames = vec![
                title("Headline"),
                Frame {
                    area: [48.0, 128.0, 499.0, 212.0],
                    color: [0; 3],
                    content: Content::Picture {
                        name: String::new(),
                    },
                },
                body,
            ];
        }
        "Book" => {
            publication.paper = Paper::A5;
            let body = Frame::text([48.0, 120.0, 324.0, 420.0], "Once upon a time.", 11.0);
            let mut next = Frame::text([48.0, 48.0, 324.0, 492.0], "", 11.0);
            if let Content::Text { continues, .. } = &mut next.content {
                *continues = true;
            }
            publication.pages = vec![
                Page {
                    frames: vec![
                        Frame::text([48.0, 56.0, 324.0, 40.0], "Chapter one", 22.0),
                        body,
                    ],
                },
                Page { frames: vec![next] },
            ];
        }
        _ => {
            publication.paper = Paper::Poster;
            publication.numbers = false;
            let mut heading = Frame::text([60.0, 640.0, 722.0, 200.0], "Big news", 110.0);
            heading.color = [255, 255, 255];
            let mut when = Frame::text([60.0, 900.0, 722.0, 120.0], "Saturday, 8 pm", 40.0);
            when.color = [255, 214, 90];
            publication.pages[0].frames = vec![
                Frame {
                    area: [0.0, 0.0, 842.0, 1191.0],
                    color: [34, 28, 70],
                    content: Content::Box,
                },
                heading,
                when,
            ];
        }
    }
    publication
}
