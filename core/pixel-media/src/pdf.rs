//! A PDF whose pages are pictures, with their text laid over them unseen so it
//! can be searched and copied.

use std::fmt::Write;

/// One page: a JPEG, its size in pixels and the size of the paper in points.
pub struct Page {
    pub jpeg: Vec<u8>,
    pub pixels: (usize, usize),
    pub points: (f32, f32),
    /// The lines of text the picture shows; empty if they are not wanted.
    pub text: Vec<Line>,
}

/// One line of text: where its baseline starts, measured in points from the
/// lower left corner of the page.
pub struct Line {
    pub text: String,
    pub x: f32,
    pub y: f32,
    pub size: f32,
    /// How wide the line is in the picture.
    pub width: f32,
}

/// The line in the standard Latin encoding of PDF, as hexadecimal. `None` if it
/// has letters outside it, which would be searched wrongly.
fn latin(text: &str) -> Option<String> {
    let mut out = String::new();
    for c in text.chars() {
        let byte = match c {
            ' '..='~' | '\u{a0}'..='\u{ff}' => c as u32 as u8,
            '€' => 0x80,
            '…' => 0x85,
            'Œ' => 0x8c,
            '‘' => 0x91,
            '’' => 0x92,
            '“' => 0x93,
            '”' => 0x94,
            '•' => 0x95,
            '–' => 0x96,
            '—' => 0x97,
            'œ' => 0x9c,
            _ => return None,
        };
        let _ = write!(out, "{byte:02X}");
    }
    Some(out)
}

/// The drawing instructions of the unseen text of a page.
fn hidden_text(lines: &[Line]) -> String {
    let mut out = String::new();
    for line in lines {
        let Some(hex) = latin(&line.text) else {
            continue;
        };
        let letters = line.text.chars().count().max(1) as f32;
        // Stretched to the width of the drawn line; a letter of the standard
        // font is about half as wide as it is tall.
        let stretch = (100.0 * line.width / (0.5 * line.size * letters)).clamp(10.0, 500.0);
        let _ = write!(
            out,
            "\nBT 3 Tr /F {:.2} Tf {stretch:.1} Tz 1 0 0 1 {:.2} {:.2} Tm <{hex}> Tj ET",
            line.size, line.x, line.y
        );
    }
    out
}

pub fn write(pages: &[Page]) -> Vec<u8> {
    let mut out = b"%PDF-1.4\n".to_vec();
    let mut offsets = Vec::new();
    let mut object = |out: &mut Vec<u8>, body: &str, stream: Option<&[u8]>| {
        offsets.push(out.len());
        out.extend(format!("{} 0 obj\n{body}", offsets.len()).into_bytes());
        if let Some(stream) = stream {
            out.extend_from_slice(b"\nstream\n");
            out.extend_from_slice(stream);
            out.extend_from_slice(b"\nendstream");
        }
        out.extend_from_slice(b"\nendobj\n");
    };
    // Objects 1 and 2 are the catalog and the page tree; each page takes three.
    object(&mut out, "<< /Type /Catalog /Pages 2 0 R >>", None);
    let kids: Vec<String> = (0..pages.len())
        .map(|i| format!("{} 0 R", 3 + i * 3))
        .collect();
    let tree = format!(
        "<< /Type /Pages /Count {} /Kids [{}] >>",
        pages.len(),
        kids.join(" ")
    );
    object(&mut out, &tree, None);
    // The font, needed only for text, comes after every page.
    let font = 3 + pages.len() * 3;
    for (i, page) in pages.iter().enumerate() {
        let first = 3 + i * 3;
        let (w, h) = page.points;
        let fonts = if page.text.is_empty() {
            String::new()
        } else {
            format!("/Font << /F {font} 0 R >> ")
        };
        let body = format!(
            "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 {w} {h}] /Contents {} 0 R \
             /Resources << {fonts}/XObject << /S {} 0 R >> >> >>",
            first + 1,
            first + 2
        );
        object(&mut out, &body, None);
        let draw = format!("q {w} 0 0 {h} 0 0 cm /S Do Q{}", hidden_text(&page.text));
        let length = format!("<< /Length {} >>", draw.len());
        object(&mut out, &length, Some(draw.as_bytes()));
        let image = format!(
            "<< /Type /XObject /Subtype /Image /Width {} /Height {} /ColorSpace /DeviceRGB \
             /BitsPerComponent 8 /Filter /DCTDecode /Length {} >>",
            page.pixels.0,
            page.pixels.1,
            page.jpeg.len()
        );
        object(&mut out, &image, Some(&page.jpeg));
    }
    if pages.iter().any(|p| !p.text.is_empty()) {
        object(
            &mut out,
            "<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica /Encoding /WinAnsiEncoding >>",
            None,
        );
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_table_points_at_every_object() {
        let page = Page {
            jpeg: vec![1, 2, 3],
            pixels: (1, 1),
            points: (10.0, 20.0),
            text: vec![Line {
                text: "Año".into(),
                x: 1.0,
                y: 2.0,
                size: 4.0,
                width: 6.0,
            }],
        };
        let out = write(&[page]);
        assert!(out.starts_with(b"%PDF-1.4") && out.ends_with(b"%%EOF\n"));
        let text = String::from_utf8_lossy(&out);
        let table = &text[text.find("xref\n0").unwrap()..];
        for (i, line) in table.lines().skip(3).take(6).enumerate() {
            let at: usize = line[..10].parse().unwrap();
            assert!(out[at..].starts_with(format!("{} 0 obj", i + 1).as_bytes()));
        }
        assert!(text.contains("<41F16F> Tj"));
        assert_eq!(latin("Ω"), None);
    }
}
