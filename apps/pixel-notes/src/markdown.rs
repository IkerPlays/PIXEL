//! Markdown as blocks to draw, and as a self-contained HTML page.

use crate::doc::Notebook;
use pulldown_cmark::{html, CowStr, Event, HeadingLevel, Options, Parser, Tag, TagEnd};

fn options() -> Options {
    Options::ENABLE_TABLES | Options::ENABLE_TASKLISTS | Options::ENABLE_STRIKETHROUGH
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Span {
    pub text: String,
    pub bold: bool,
    pub italic: bool,
    pub code: bool,
    pub strike: bool,
    pub link: Option<String>,
}

#[derive(Debug, Clone, PartialEq)]
pub enum Marker {
    Bullet,
    Number(u64),
    /// Whether it is done and where its `[` is in the source.
    Task(bool, usize),
}

#[derive(Debug, Clone, PartialEq)]
pub enum Block {
    Heading(u8, Vec<Span>),
    Paragraph {
        spans: Vec<Span>,
        quoted: bool,
    },
    Item {
        depth: usize,
        marker: Marker,
        spans: Vec<Span>,
    },
    Code(String),
    Image {
        name: String,
        alt: String,
    },
    Table(Vec<Vec<Vec<Span>>>),
    Rule,
}

#[derive(Default)]
struct Builder {
    blocks: Vec<Block>,
    spans: Vec<Span>,
    style: Span,
    /// Next number of each open list; `None` for bullets.
    lists: Vec<Option<u64>>,
    marker: Option<Marker>,
    quotes: usize,
    heading: Option<u8>,
    code: Option<String>,
    image: Option<(String, String)>,
    table: Vec<Vec<Vec<Span>>>,
}

impl Builder {
    fn text(&mut self, text: &str) {
        if let Some(code) = &mut self.code {
            code.push_str(text);
        } else if let Some((_, alt)) = &mut self.image {
            alt.push_str(text);
        } else {
            self.spans.push(Span {
                text: text.to_owned(),
                ..self.style.clone()
            });
        }
    }

    /// Turns the text gathered so far into a block of the right kind.
    fn flush(&mut self) {
        if self.spans.is_empty() && self.marker.is_none() {
            return;
        }
        let spans = note_links(std::mem::take(&mut self.spans));
        let block = if let Some(level) = self.heading {
            Block::Heading(level, spans)
        } else if let Some(marker) = self.marker.take() {
            Block::Item {
                depth: self.lists.len().saturating_sub(1),
                marker,
                spans,
            }
        } else {
            Block::Paragraph {
                spans,
                quoted: self.quotes > 0,
            }
        };
        self.blocks.push(block);
    }
}

pub fn parse(source: &str) -> Vec<Block> {
    let mut b = Builder::default();
    for (event, range) in Parser::new_ext(source, options()).into_offset_iter() {
        match event {
            Event::Start(tag) => match tag {
                Tag::Heading { level, .. } => {
                    b.flush();
                    b.heading = Some(match level {
                        HeadingLevel::H1 => 1,
                        HeadingLevel::H2 => 2,
                        _ => 3,
                    });
                }
                Tag::List(start) => {
                    b.flush();
                    b.lists.push(start);
                }
                Tag::Item => {
                    b.flush();
                    b.marker = Some(match b.lists.last_mut() {
                        Some(Some(n)) => {
                            *n += 1;
                            Marker::Number(*n - 1)
                        }
                        _ => Marker::Bullet,
                    });
                }
                Tag::BlockQuote(_) => {
                    b.flush();
                    b.quotes += 1;
                }
                Tag::CodeBlock(_) => {
                    b.flush();
                    b.code = Some(String::new());
                }
                Tag::Image { dest_url, .. } => {
                    b.flush();
                    b.image = Some((dest_url.into_string(), String::new()));
                }
                Tag::Emphasis => b.style.italic = true,
                Tag::Strong => b.style.bold = true,
                Tag::Strikethrough => b.style.strike = true,
                Tag::Link { dest_url, .. } => b.style.link = Some(dest_url.into_string()),
                Tag::Table(_) => {
                    b.flush();
                    b.table.clear();
                }
                Tag::TableHead | Tag::TableRow => b.table.push(Vec::new()),
                _ => {}
            },
            Event::End(tag) => match tag {
                TagEnd::Heading(_) => {
                    b.flush();
                    b.heading = None;
                }
                TagEnd::Paragraph | TagEnd::Item => b.flush(),
                TagEnd::List(_) => {
                    b.flush();
                    b.lists.pop();
                }
                TagEnd::BlockQuote(_) => {
                    b.flush();
                    b.quotes = b.quotes.saturating_sub(1);
                }
                TagEnd::CodeBlock => {
                    let code = b.code.take().unwrap_or_default();
                    b.blocks.push(Block::Code(code.trim_end().to_owned()));
                }
                TagEnd::Image => {
                    if let Some((name, alt)) = b.image.take() {
                        b.blocks.push(Block::Image { name, alt });
                    }
                }
                TagEnd::Emphasis => b.style.italic = false,
                TagEnd::Strong => b.style.bold = false,
                TagEnd::Strikethrough => b.style.strike = false,
                TagEnd::Link => b.style.link = None,
                TagEnd::TableCell => {
                    let cell = note_links(std::mem::take(&mut b.spans));
                    if let Some(row) = b.table.last_mut() {
                        row.push(cell);
                    }
                }
                TagEnd::Table => b.blocks.push(Block::Table(std::mem::take(&mut b.table))),
                _ => {}
            },
            Event::Text(t) | Event::Html(t) | Event::InlineHtml(t) => b.text(&t),
            Event::Code(t) => {
                b.style.code = true;
                b.text(&t);
                b.style.code = false;
            }
            Event::TaskListMarker(done) => {
                b.marker = Some(Marker::Task(done, range.start));
            }
            Event::SoftBreak => b.text(" "),
            Event::HardBreak => b.text("\n"),
            Event::Rule => {
                b.flush();
                b.blocks.push(Block::Rule);
            }
            _ => {}
        }
    }
    b.flush();
    b.blocks
}

/// How the link of a `[[Title]]` starts.
pub const NOTE_LINK: &str = "note:";

/// Turns `[[Title]]` into a link to the note with that title. Code is left alone.
fn note_links(spans: Vec<Span>) -> Vec<Span> {
    // The parser hands brackets over one by one: put equal neighbours back together.
    let mut joined: Vec<Span> = Vec::new();
    for span in spans {
        match joined.last_mut() {
            Some(last) if same_style(last, &span) => last.text.push_str(&span.text),
            _ => joined.push(span),
        }
    }
    let mut out = Vec::new();
    for span in joined {
        if span.code || span.link.is_some() {
            out.push(span);
            continue;
        }
        let piece = |text: &str, link: Option<String>| Span {
            text: text.to_owned(),
            link,
            ..span.clone()
        };
        let mut rest = span.text.as_str();
        while let Some((before, after)) = rest.split_once("[[") {
            let Some((title, tail)) = after.split_once("]]") else {
                break;
            };
            if title.trim().is_empty() || title.contains('[') {
                out.push(piece(&format!("{before}[["), None));
                rest = after;
                continue;
            }
            if !before.is_empty() {
                out.push(piece(before, None));
            }
            let link = format!("{NOTE_LINK}{}", title.trim());
            out.push(piece(title.trim(), Some(link)));
            rest = tail;
        }
        if !rest.is_empty() {
            out.push(piece(rest, None));
        }
    }
    out
}

fn same_style(a: &Span, b: &Span) -> bool {
    a.bold == b.bold
        && a.italic == b.italic
        && a.code == b.code
        && a.strike == b.strike
        && a.link == b.link
}

/// Links that are safe to follow from a page or from the preview.
pub fn web_link(url: &str) -> bool {
    ["http://", "https://", "mailto:"]
        .iter()
        .any(|scheme| url.to_ascii_lowercase().starts_with(scheme))
}

fn base64(bytes: &[u8]) -> String {
    const SET: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::with_capacity(bytes.len().div_ceil(3) * 4);
    for chunk in bytes.chunks(3) {
        let mut n = 0u32;
        for i in 0..3 {
            n = n << 8 | u32::from(chunk.get(i).copied().unwrap_or(0));
        }
        for i in 0..4 {
            if i <= chunk.len() {
                out.push(SET[(n >> (18 - 6 * i) & 63) as usize] as char);
            } else {
                out.push('=');
            }
        }
    }
    out
}

/// The note as one HTML file, with attached images inside it. HTML written in the
/// note is shown as text, and only web links are kept, so that sharing the page
/// never runs anything.
pub fn page(book: &Notebook, title: &str, source: &str) -> String {
    let events = Parser::new_ext(source, options()).map(|event| match event {
        Event::Html(t) | Event::InlineHtml(t) => Event::Text(t),
        Event::Start(Tag::Link {
            link_type,
            dest_url,
            title,
            id,
        }) => Event::Start(Tag::Link {
            link_type,
            dest_url: if web_link(&dest_url) {
                dest_url
            } else {
                CowStr::Borrowed("#")
            },
            title,
            id,
        }),
        Event::Start(Tag::Image {
            link_type,
            dest_url,
            title,
            id,
        }) => {
            let dest_url = match book.attachments.get(dest_url.as_ref()) {
                Some(bytes) => {
                    let kind = match dest_url.rsplit_once('.').map(|(_, e)| e) {
                        Some("jpg" | "jpeg") => "jpeg",
                        Some("gif") => "gif",
                        Some("webp") => "webp",
                        _ => "png",
                    };
                    format!("data:image/{kind};base64,{}", base64(bytes)).into()
                }
                None if web_link(&dest_url) => dest_url,
                None => CowStr::Borrowed(""),
            };
            Event::Start(Tag::Image {
                link_type,
                dest_url,
                title,
                id,
            })
        }
        other => other,
    });
    let mut body = String::new();
    html::push_html(&mut body, events);
    let title = title
        .replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;");
    format!(
        "<!DOCTYPE html>\n<html>\n<head>\n<meta charset=\"utf-8\">\n<title>{title}</title>\n\
         <style>body{{font:16px/1.6 system-ui,sans-serif;max-width:720px;margin:40px auto;\
         padding:0 16px}}img{{max-width:100%}}pre{{background:#f2f2f4;padding:12px;overflow:auto}}\
         td,th{{border:1px solid #ccc;padding:4px 10px}}table{{border-collapse:collapse}}\
         blockquote{{margin:16px 0;padding:0 0 0 14px;border-left:3px solid #c4c8d6;color:#555}}</style>\n\
         </head>\n<body>\n{body}</body>\n</html>\n"
    )
}
