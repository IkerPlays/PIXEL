//! What a code says, how it looks, and reading codes back from pictures.

use pixel_core::{Error, Result};
use pixel_renderer::Raster;
use qrcode::{Color, EcLevel, QrCode};
use serde::{Deserialize, Serialize};
use std::fmt::Write;

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum Kind {
    #[default]
    Text,
    Link,
    Wifi,
    Email,
    Phone,
    Contact,
}

impl Kind {
    pub const ALL: [Kind; 6] = [
        Kind::Text,
        Kind::Link,
        Kind::Wifi,
        Kind::Email,
        Kind::Phone,
        Kind::Contact,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Kind::Text => "Text",
            Kind::Link => "Link",
            Kind::Wifi => "Wi-Fi",
            Kind::Email => "Email",
            Kind::Phone => "Phone",
            Kind::Contact => "Contact",
        }
    }

    /// What each field asks for.
    pub fn fields(self) -> &'static [&'static str] {
        match self {
            Kind::Text => &["Text"],
            Kind::Link => &["Link"],
            Kind::Wifi => &["Network name", "Password"],
            Kind::Email => &["Email", "Subject", "Message"],
            Kind::Phone => &["Phone"],
            Kind::Contact => &["Name", "Phone", "Email"],
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Code {
    pub kind: Kind,
    pub fields: [String; 3],
    /// Error correction, 0 (least) to 3 (most damage survived).
    pub level: u8,
    pub dark: [u8; 3],
    pub light: [u8; 3],
    pub dots: bool,
    /// Blank modules around the code.
    pub margin: u32,
}

impl Default for Code {
    fn default() -> Self {
        Self {
            kind: Kind::Text,
            fields: Default::default(),
            level: 1,
            dark: [16, 16, 20],
            light: [255, 255, 255],
            dots: false,
            margin: 4,
        }
    }
}

/// Backslash-escapes the characters that separate fields in Wi-Fi codes.
fn escape(text: &str) -> String {
    let mut out = String::new();
    for c in text.chars() {
        if matches!(c, '\\' | ';' | ',' | ':' | '"') {
            out.push('\\');
        }
        out.push(c);
    }
    out
}

fn percent(text: &str) -> String {
    let mut out = String::new();
    for byte in text.bytes() {
        if byte.is_ascii_alphanumeric() || b"-_.~@".contains(&byte) {
            out.push(byte as char);
        } else {
            let _ = write!(out, "%{byte:02X}");
        }
    }
    out
}

/// Dots per module of a saved picture.
const SCALE: u32 = 16;

impl Code {
    /// The text stored in the code, or nothing while the first field is empty.
    pub fn payload(&self) -> Option<String> {
        let [a, b, c] = &self.fields;
        if a.is_empty() {
            return None;
        }
        // Line breaks would start new vCard properties.
        let line = |s: &str| s.replace(['\r', '\n'], " ");
        Some(match self.kind {
            Kind::Text => a.clone(),
            Kind::Link if a.contains(':') => a.clone(),
            Kind::Link => format!("https://{a}"),
            Kind::Wifi if b.is_empty() => format!("WIFI:T:nopass;S:{};;", escape(a)),
            Kind::Wifi => format!("WIFI:T:WPA;S:{};P:{};;", escape(a), escape(b)),
            Kind::Email => format!(
                "mailto:{}?subject={}&body={}",
                percent(a),
                percent(b),
                percent(c)
            ),
            Kind::Phone => format!("tel:{a}"),
            Kind::Contact => format!(
                "BEGIN:VCARD\nVERSION:3.0\nFN:{}\nTEL:{}\nEMAIL:{}\nEND:VCARD",
                line(a),
                line(b),
                line(c)
            ),
        })
    }

    /// Modules per side and which of them are dark, without the margin.
    pub fn matrix(&self) -> Result<(u32, Vec<bool>)> {
        let payload = self
            .payload()
            .ok_or_else(|| Error::msg("there is nothing to encode"))?;
        let level = match self.level {
            0 => EcLevel::L,
            1 => EcLevel::M,
            2 => EcLevel::Q,
            _ => EcLevel::H,
        };
        let code = QrCode::with_error_correction_level(payload, level)
            .map_err(|_| Error::msg("too much text for one QR code"))?;
        let dark = code.to_colors().iter().map(|c| *c == Color::Dark).collect();
        Ok((code.width() as u32, dark))
    }

    /// Whether phones may struggle: too little contrast, or light on dark.
    pub fn hard_to_read(&self) -> bool {
        let luma =
            |[r, g, b]: [u8; 3]| 0.299 * f32::from(r) + 0.587 * f32::from(g) + 0.114 * f32::from(b);
        luma(self.light) - luma(self.dark) < 90.0
    }

    /// The three corner squares stay solid even with round dots: readers look
    /// for them.
    fn in_finder(x: u32, y: u32, side: u32) -> bool {
        (x < 7 && y < 7) || (x >= side - 7 && y < 7) || (x < 7 && y >= side - 7)
    }

    pub fn picture(&self) -> Result<Raster> {
        let (side, dark) = self.matrix()?;
        let margin = self.margin.min(16);
        let pixels = ((side + 2 * margin) * SCALE) as usize;
        let [r, g, b] = self.light;
        let mut out = Raster::filled(pixels, pixels, [r, g, b, 255]);
        let [r, g, b] = self.dark;
        let centre = SCALE as f32 / 2.0;
        for (i, _) in dark.iter().enumerate().filter(|(_, d)| **d) {
            let (x, y) = (i as u32 % side, i as u32 / side);
            let round = self.dots && !Self::in_finder(x, y, side);
            for dy in 0..SCALE {
                for dx in 0..SCALE {
                    let away = (dx as f32 + 0.5 - centre).hypot(dy as f32 + 0.5 - centre);
                    if !round || away <= centre * 0.92 {
                        out.set_pixel(
                            ((x + margin) * SCALE + dx) as usize,
                            ((y + margin) * SCALE + dy) as usize,
                            [r, g, b, 255],
                        );
                    }
                }
            }
        }
        Ok(out)
    }

    pub fn svg(&self) -> Result<String> {
        let (side, dark) = self.matrix()?;
        let margin = self.margin.min(16);
        let total = side + 2 * margin;
        let hex = |[r, g, b]: [u8; 3]| format!("#{r:02x}{g:02x}{b:02x}");
        let mut out = format!(
            "<svg xmlns=\"http://www.w3.org/2000/svg\" viewBox=\"0 0 {total} {total}\" \
             width=\"{0}\" height=\"{0}\">\n<rect width=\"{total}\" height=\"{total}\" \
             fill=\"{1}\"/>\n<g fill=\"{2}\">\n",
            total * SCALE,
            hex(self.light),
            hex(self.dark)
        );
        for (i, _) in dark.iter().enumerate().filter(|(_, d)| **d) {
            let (x, y) = (i as u32 % side, i as u32 / side);
            let (px, py) = (x + margin, y + margin);
            if self.dots && !Self::in_finder(x, y, side) {
                let _ = writeln!(out, "<circle cx=\"{px}.5\" cy=\"{py}.5\" r=\"0.46\"/>");
            } else {
                let _ = writeln!(
                    out,
                    "<rect x=\"{px}\" y=\"{py}\" width=\"1\" height=\"1\"/>"
                );
            }
        }
        out.push_str("</g>\n</svg>\n");
        Ok(out)
    }
}

/// The text of every QR code found in a picture.
pub fn read(image: &Raster) -> Vec<String> {
    let mut prepared =
        rqrr::PreparedImage::prepare_from_greyscale(image.width, image.height, |x, y| {
            let [r, g, b, a] = image.pixel(x, y);
            let luma = (u32::from(r) * 77 + u32::from(g) * 150 + u32::from(b) * 29) >> 8;
            // Transparent parts count as white paper.
            (255 - (255 - luma) * u32::from(a) / 255) as u8
        });
    prepared
        .detect_grids()
        .into_iter()
        .filter_map(|grid| grid.decode().ok().map(|(_, text)| text))
        .collect()
}
