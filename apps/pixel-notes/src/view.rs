//! Draws parsed Markdown.

use crate::doc::Notebook;
use crate::markdown::{web_link, Block, Marker, Span, NOTE_LINK};
use egui::{RichText, Ui};
use pixel_ui::theme::strong_family;
use std::collections::HashMap;

/// What was clicked in the preview.
pub enum Clicked {
    /// A task box, by where it is in the source.
    Task(usize),
    /// A `[[Title]]` link.
    Note(String),
}

/// Decoded pictures, by attachment name; `None` for files that are not pictures.
pub type Pictures = HashMap<String, Option<egui::TextureHandle>>;

fn spans(
    ui: &mut Ui,
    spans: &[Span],
    size: f32,
    strong: bool,
    wrap: bool,
    clicked: &mut Option<Clicked>,
) {
    let draw = |ui: &mut Ui| {
        if !wrap {
            // Table columns take the width of their words.
            ui.style_mut().wrap_mode = Some(egui::TextWrapMode::Extend);
        }
        ui.spacing_mut().item_spacing.x = 0.0;
        for span in spans {
            let mut text = RichText::new(&span.text).size(size);
            if span.bold || strong {
                text = text.family(strong_family());
            }
            if span.italic {
                text = text.italics();
            }
            if span.code {
                text = text.code();
            }
            if span.strike {
                text = text.strikethrough();
            }
            match &span.link {
                Some(url) if web_link(url) => {
                    let color = ui.visuals().selection.stroke.color;
                    ui.hyperlink_to(text.color(color).underline(), url);
                }
                Some(url) if url.starts_with(NOTE_LINK) => {
                    let color = ui.visuals().selection.stroke.color;
                    if ui.link(text.color(color)).clicked() {
                        *clicked = Some(Clicked::Note(url[NOTE_LINK.len()..].to_owned()));
                    }
                }
                _ => {
                    ui.label(text);
                }
            }
        }
    };
    if wrap {
        ui.horizontal_wrapped(draw);
    } else {
        ui.horizontal(draw);
    }
}

fn picture(ui: &mut Ui, book: &Notebook, pictures: &mut Pictures, name: &str, alt: &str) {
    let texture = pictures.entry(name.to_owned()).or_insert_with(|| {
        let bytes = book.attachments.get(name)?;
        let image = pixel_media::images::decode(bytes).ok()?;
        // Larger pictures than the graphics card accepts are left out.
        (image.width <= 8192 && image.height <= 8192)
            .then(|| pixel_ui::media::texture(ui.ctx(), name, &image))
    });
    match texture {
        Some(texture) => {
            let size = texture.resolution_vec2();
            let scale = (ui.available_width() / size.x).min(1.0);
            ui.image((texture.id(), size * scale));
        }
        None => {
            ui.weak(format!("[{}]", if alt.is_empty() { name } else { alt }));
        }
    }
}

/// Returns what was clicked, if anything.
pub fn show(
    ui: &mut Ui,
    blocks: &[Block],
    book: &Notebook,
    pictures: &mut Pictures,
) -> Option<Clicked> {
    let mut clicked = None;
    let body = egui::TextStyle::Body.resolve(ui.style()).size + 1.0;
    for (index, block) in blocks.iter().enumerate() {
        ui.push_id(index, |ui| match block {
            Block::Heading(level, content) => {
                ui.add_space(6.0);
                let size = body + [13.0, 7.0, 3.0][usize::from(*level - 1)];
                spans(ui, content, size, true, true, &mut clicked);
            }
            Block::Paragraph {
                spans: content,
                quoted: false,
            } => spans(ui, content, body, false, true, &mut clicked),
            Block::Paragraph {
                spans: content,
                quoted: true,
            } => {
                let accent = ui.visuals().selection.stroke.color;
                let response = egui::Frame::new()
                    .inner_margin(egui::Margin {
                        left: 14,
                        ..Default::default()
                    })
                    .show(ui, |ui| spans(ui, content, body, false, true, &mut clicked))
                    .response;
                let bar = response.rect.with_max_x(response.rect.left() + 3.0);
                ui.painter().rect_filled(bar, 1.5, accent);
            }
            Block::Item {
                depth,
                marker,
                spans: content,
            } => {
                ui.horizontal_top(|ui| {
                    ui.add_space(8.0 + 20.0 * *depth as f32);
                    match marker {
                        Marker::Bullet => {
                            ui.label("•");
                        }
                        Marker::Number(n) => {
                            ui.label(format!("{n}."));
                        }
                        Marker::Task(done, at) => {
                            let mut checked = *done;
                            if ui.checkbox(&mut checked, "").changed() {
                                clicked = Some(Clicked::Task(*at));
                            }
                        }
                    }
                    ui.vertical(|ui| spans(ui, content, body, false, true, &mut clicked));
                });
            }
            Block::Code(code) => {
                pixel_ui::widgets::card(ui).show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    ui.add(egui::Label::new(RichText::new(code).monospace()).wrap());
                });
            }
            Block::Image { name, alt } => picture(ui, book, pictures, name, alt),
            Block::Table(rows) => {
                egui::Grid::new("table")
                    .striped(true)
                    .spacing([18.0, 6.0])
                    .show(ui, |ui| {
                        for (r, row) in rows.iter().enumerate() {
                            for cell in row {
                                spans(ui, cell, body, r == 0, false, &mut clicked);
                            }
                            ui.end_row();
                        }
                    });
            }
            Block::Rule => {
                ui.separator();
            }
        });
    }
    clicked
}
