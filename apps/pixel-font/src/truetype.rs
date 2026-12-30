//! Writes a font as a TrueType file.

use crate::font::{oriented, Contour, Font, Glyph, ASCENDER, CAP_HEIGHT, DESCENDER, EM, X_HEIGHT};

fn put16(out: &mut Vec<u8>, v: u16) {
    out.extend_from_slice(&v.to_be_bytes());
}

fn put_i16(out: &mut Vec<u8>, v: i16) {
    out.extend_from_slice(&v.to_be_bytes());
}

fn put32(out: &mut Vec<u8>, v: u32) {
    out.extend_from_slice(&v.to_be_bytes());
}

/// Left, bottom, right and top of the points.
fn bounds(contours: &[Contour]) -> Option<[i16; 4]> {
    let mut points = contours.iter().flatten();
    let first = points.next()?;
    Some(points.fold([first.x, first.y, first.x, first.y], |b, p| {
        [b[0].min(p.x), b[1].min(p.y), b[2].max(p.x), b[3].max(p.y)]
    }))
}

fn glyph_data(contours: &[Contour]) -> Vec<u8> {
    let Some(b) = bounds(contours) else {
        return Vec::new();
    };
    let mut out = Vec::new();
    put_i16(&mut out, contours.len() as i16);
    b.iter().for_each(|v| put_i16(&mut out, *v));
    let mut end = 0;
    for contour in contours {
        end += contour.len();
        put16(&mut out, end as u16 - 1);
    }
    put16(&mut out, 0); // no instructions
                        // Every coordinate as a full signed step: longer, and simple.
    out.extend(contours.iter().flatten().map(|p| u8::from(p.on)));
    for axis in [0, 1] {
        let mut last = 0;
        for p in contours.iter().flatten() {
            let v = if axis == 0 { p.x } else { p.y };
            put_i16(&mut out, v - last);
            last = v;
        }
    }
    while out.len() % 4 != 0 {
        out.push(0);
    }
    out
}

/// The box shown for characters the font does not have.
fn missing() -> Glyph {
    let square = |a: i16, b: i16, c: i16, d: i16| {
        [(a, b), (a, d), (c, d), (c, b)]
            .map(|(x, y)| crate::font::Point { x, y, on: true })
            .to_vec()
    };
    Glyph {
        width: 500,
        contours: vec![square(50, 0, 450, 700), square(100, 50, 400, 650)],
    }
}

/// Segments of the format 4 character map, and the table itself.
fn cmap(chars: &[char]) -> Vec<u8> {
    // Runs of consecutive characters, whose glyphs are consecutive too.
    let mut segments: Vec<(u16, u16, u16)> = Vec::new();
    for (i, c) in chars.iter().enumerate() {
        let code = u32::from(*c) as u16;
        let glyph = i as u16 + 1;
        match segments.last_mut() {
            Some((_, end, _)) if *end + 1 == code => *end = code,
            _ => segments.push((code, code, glyph.wrapping_sub(code))),
        }
    }
    segments.push((0xFFFF, 0xFFFF, 1));
    let count = segments.len() as u16;
    let power = 1u16 << count.ilog2();
    let mut sub = Vec::new();
    for v in [
        4,
        16 + 8 * count,
        0,
        count * 2,
        power * 2,
        count.ilog2() as u16,
        (count - power) * 2,
    ] {
        put16(&mut sub, v);
    }
    segments.iter().for_each(|s| put16(&mut sub, s.1));
    put16(&mut sub, 0);
    segments.iter().for_each(|s| put16(&mut sub, s.0));
    segments.iter().for_each(|s| put16(&mut sub, s.2));
    segments.iter().for_each(|_| put16(&mut sub, 0));
    let mut out = Vec::new();
    // One table, for Windows Unicode.
    for v in [0, 1, 3, 1] {
        put16(&mut out, v);
    }
    put32(&mut out, 12);
    out.extend(sub);
    out
}

fn names(family: &str) -> Vec<u8> {
    let full = format!("{family} Regular");
    let postscript: String = family
        .chars()
        .filter(char::is_ascii_alphanumeric)
        .take(50)
        .collect();
    let postscript = format!("{postscript}-Regular");
    let records = [
        (1, family),
        (2, "Regular"),
        (3, &full),
        (4, &full),
        (5, "Version 1.0"),
        (6, &postscript),
    ];
    let mut out = Vec::new();
    let mut strings = Vec::new();
    for v in [0, records.len() as u16, 6 + 12 * records.len() as u16] {
        put16(&mut out, v);
    }
    for (id, text) in records {
        let bytes: Vec<u8> = text.encode_utf16().flat_map(u16::to_be_bytes).collect();
        for v in [3, 1, 0x409, id, bytes.len() as u16, strings.len() as u16] {
            put16(&mut out, v);
        }
        strings.extend(bytes);
    }
    out.extend(strings);
    out
}

fn checksum(data: &[u8]) -> u32 {
    data.chunks(4).fold(0, |sum: u32, chunk| {
        let mut word = [0; 4];
        word[..chunk.len()].copy_from_slice(chunk);
        sum.wrapping_add(u32::from_be_bytes(word))
    })
}

/// The `kern` table, empty when no pair has both its letters in the font.
fn kerning(font: &Font, chars: &[char]) -> Vec<u8> {
    // Glyph 0 is the missing one, so the letters start at 1.
    let index = |c: char| chars.binary_search(&c).ok().map(|i| i as u16 + 1);
    let mut pairs: Vec<(u16, u16, i16)> = font
        .kerning
        .iter()
        .filter_map(|(pair, value)| {
            let mut letters = pair.chars();
            let (left, right) = (letters.next()?, letters.next()?);
            Some((index(left)?, index(right)?, *value))
        })
        .collect();
    if pairs.is_empty() {
        return Vec::new();
    }
    pairs.sort_unstable();
    let count = pairs.len() as u16;
    let power = 15 - count.leading_zeros() as u16;
    let range = 6 << power;
    let mut out = Vec::new();
    // Table version and number of subtables; then one horizontal list of pairs.
    let header = [
        0,
        1,
        0,
        14 + 6 * count,
        1,
        count,
        range,
        power,
        6 * count - range,
    ];
    header.into_iter().for_each(|v| put16(&mut out, v));
    for (left, right, value) in pairs {
        put16(&mut out, left);
        put16(&mut out, right);
        put_i16(&mut out, value);
    }
    out
}

/// The bytes of a `.ttf` file.
pub fn write(font: &Font) -> Vec<u8> {
    let chars: Vec<char> = font
        .glyphs
        .keys()
        .copied()
        .filter(|c| u32::from(*c) < 0xFFFF)
        .collect();
    let notdef = missing();
    let glyphs: Vec<(u16, Vec<Contour>)> = std::iter::once(&notdef)
        .chain(chars.iter().map(|c| &font.glyphs[c]))
        .map(|g| (g.width, oriented(&g.contours)))
        .collect();

    let mut glyf = Vec::new();
    let mut loca = Vec::new();
    let mut hmtx = Vec::new();
    let mut all = [0i16; 4];
    let (mut max_points, mut max_contours) = (0, 0);
    let mut widest = 0;
    let (mut min_left, mut min_right, mut max_extent) = (i16::MAX, i16::MAX, i16::MIN);
    for (width, contours) in &glyphs {
        put32(&mut loca, glyf.len() as u32);
        glyf.extend(glyph_data(contours));
        let b = bounds(contours);
        put16(&mut hmtx, *width);
        put_i16(&mut hmtx, b.map_or(0, |b| b[0]));
        widest = widest.max(*width);
        if let Some(b) = b {
            all = [
                all[0].min(b[0]),
                all[1].min(b[1]),
                all[2].max(b[2]),
                all[3].max(b[3]),
            ];
            max_points = max_points.max(contours.iter().map(Vec::len).sum::<usize>());
            max_contours = max_contours.max(contours.len());
            min_left = min_left.min(b[0]);
            min_right = min_right.min((*width as i16).saturating_sub(b[2]));
            max_extent = max_extent.max(b[2]);
        }
    }
    put32(&mut loca, glyf.len() as u32);
    let count = glyphs.len() as u16;

    let mut head = Vec::new();
    put32(&mut head, 0x0001_0000);
    put32(&mut head, 0x0001_0000);
    put32(&mut head, 0); // filled in at the end
    put32(&mut head, 0x5F0F_3CF5);
    put16(&mut head, 0b11);
    put16(&mut head, EM as u16);
    // Created and modified, in seconds since 1904: the start of 2024.
    for _ in 0..2 {
        put32(&mut head, 0);
        put32(&mut head, 3_786_825_600);
    }
    all.iter().for_each(|v| put_i16(&mut head, *v));
    for v in [0, 8, 2, 1, 0] {
        put16(&mut head, v);
    }

    // Accents may reach above the ascender; clipping must allow for it.
    let top = all[3].max(ASCENDER);
    let bottom = all[1].min(DESCENDER);
    let mut hhea = Vec::new();
    put32(&mut hhea, 0x0001_0000);
    for v in [top, bottom, 0, widest as i16] {
        put_i16(&mut hhea, v);
    }
    for v in [min_left, min_right, max_extent] {
        put_i16(
            &mut hhea,
            if v == i16::MAX || v == i16::MIN { 0 } else { v },
        );
    }
    for v in [1, 0, 0, 0, 0, 0, 0, 0, count] {
        put16(&mut hhea, v);
    }

    let mut maxp = Vec::new();
    put32(&mut maxp, 0x0001_0000);
    // Fourteen numbers: glyphs, points, contours, then the limits of composite
    // glyphs and hinting programs, of which there are none.
    let mut limits = [0u16; 14];
    limits[..3].copy_from_slice(&[count, max_points as u16, max_contours as u16]);
    limits[5] = 2; // zones
    limits.iter().for_each(|v| put16(&mut maxp, *v));

    let average = glyphs.iter().map(|g| u32::from(g.0)).sum::<u32>() / u32::from(count);
    let first = chars.first().map_or(32, |c| u32::from(*c) as u16);
    let last = chars.last().map_or(32, |c| u32::from(*c) as u16);
    let mut os2 = Vec::new();
    for v in [4, average as u16, 400, 5, 0] {
        put16(&mut os2, v);
    }
    for v in [650, 600, 0, 75, 650, 600, 0, 350, 50, 300, 0] {
        put_i16(&mut os2, v);
    }
    os2.extend_from_slice(&[0; 10]); // panose
    for v in [1, 0, 0, 0] {
        put32(&mut os2, v);
    }
    os2.extend_from_slice(b"PIXL");
    for v in [0x40, first, last] {
        put16(&mut os2, v);
    }
    for v in [ASCENDER, DESCENDER, 0, top, -bottom] {
        put_i16(&mut os2, v);
    }
    put32(&mut os2, 1);
    put32(&mut os2, 0);
    for v in [X_HEIGHT, CAP_HEIGHT] {
        put_i16(&mut os2, v);
    }
    for v in [0, 32, 1] {
        put16(&mut os2, v);
    }

    let mut post = Vec::new();
    put32(&mut post, 0x0003_0000);
    put32(&mut post, 0);
    put_i16(&mut post, -100);
    put_i16(&mut post, 50);
    post.extend_from_slice(&[0; 20]);

    // The directory is sorted by tag.
    let mut tables: Vec<(&[u8; 4], Vec<u8>)> = vec![
        (b"OS/2", os2),
        (b"cmap", cmap(&chars)),
        (b"glyf", glyf),
        (b"head", head),
        (b"hhea", hhea),
        (b"hmtx", hmtx),
        (b"loca", loca),
        (b"maxp", maxp),
        (b"name", names(&font.family)),
        (b"post", post),
    ];
    let kern = kerning(font, &chars);
    if !kern.is_empty() {
        // After "hmtx" and before "loca".
        tables.insert(6, (b"kern", kern));
    }
    let mut out = Vec::new();
    put32(&mut out, 0x0001_0000);
    // Between 8 and 15 tables, so the search fields only differ in the last one.
    let number = tables.len() as u16;
    for v in [number, 128, 3, number * 16 - 128] {
        put16(&mut out, v);
    }
    let mut offset = 12 + 16 * tables.len();
    let mut head_at = 0;
    for (tag, data) in &tables {
        out.extend_from_slice(*tag);
        put32(&mut out, checksum(data));
        put32(&mut out, offset as u32);
        put32(&mut out, data.len() as u32);
        if *tag == b"head" {
            head_at = offset;
        }
        offset += data.len().next_multiple_of(4);
    }
    for (_, data) in &tables {
        out.extend_from_slice(data);
        out.resize(out.len().next_multiple_of(4), 0);
    }
    let adjustment = 0xB1B0_AFBA_u32.wrapping_sub(checksum(&out));
    out[head_at + 8..head_at + 12].copy_from_slice(&adjustment.to_be_bytes());
    out
}
