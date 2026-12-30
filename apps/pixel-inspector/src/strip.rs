//! Removes metadata (camera, place, dates, comments) from JPEG, PNG and WebP
//! pictures without compressing them again.

use pixel_core::{Error, Result};

fn broken() -> Error {
    Error::msg("the picture is damaged")
}

/// A metadata block holding nothing but the orientation, so that a photo taken
/// sideways still shows upright.
fn orientation_only(value: u16) -> Vec<u8> {
    let mut tiff = b"MM\0*\0\0\0\x08\0\x01\x01\x12\0\x03\0\0\0\x01".to_vec();
    tiff.extend_from_slice(&value.to_be_bytes());
    tiff.extend_from_slice(&[0; 6]);
    tiff
}

fn orientation(bytes: &[u8]) -> Option<u16> {
    let data = exif::Reader::new()
        .read_from_container(&mut std::io::Cursor::new(bytes))
        .ok()?;
    let field = data.get_field(exif::Tag::Orientation, exif::In::PRIMARY)?;
    let value = field.value.get_uint(0)?;
    (2..=8).contains(&value).then_some(value as u16)
}

fn jpeg(bytes: &[u8]) -> Result<Vec<u8>> {
    let mut out = vec![0xff, 0xd8];
    if let Some(turn) = orientation(bytes) {
        let mut body = b"Exif\0\0".to_vec();
        body.extend(orientation_only(turn));
        out.extend_from_slice(&[0xff, 0xe1]);
        out.extend_from_slice(&((body.len() + 2) as u16).to_be_bytes());
        out.extend(body);
    }
    let mut at = 2;
    loop {
        let [0xff, marker] = *bytes.get(at..at + 2).ok_or_else(broken)? else {
            return Err(broken());
        };
        // From the start of the scan on, everything is the picture itself.
        if marker == 0xda {
            out.extend_from_slice(&bytes[at..]);
            return Ok(out);
        }
        let length = bytes.get(at + 2..at + 4).ok_or_else(broken)?;
        let end = at + 2 + usize::from(u16::from_be_bytes([length[0], length[1]]));
        let segment = bytes.get(at..end).ok_or_else(broken)?;
        // APP1 is EXIF and XMP, APP13 is IPTC, FE is a comment.
        if !matches!(marker, 0xe1 | 0xed | 0xfe) {
            out.extend_from_slice(segment);
        }
        at = end;
    }
}

fn crc32(bytes: &[u8]) -> u32 {
    !bytes.iter().fold(!0u32, |crc, b| {
        (0..8).fold(crc ^ u32::from(*b), |c, _| {
            (c >> 1) ^ (0xedb8_8320 & 0u32.wrapping_sub(c & 1))
        })
    })
}

fn png(bytes: &[u8]) -> Result<Vec<u8>> {
    let turn = orientation(bytes);
    let mut out = bytes[..8].to_vec();
    let mut at = 8;
    while at < bytes.len() {
        let header = bytes.get(at..at + 8).ok_or_else(broken)?;
        let length = u32::from_be_bytes([header[0], header[1], header[2], header[3]]) as usize;
        let kind = &header[4..8];
        let end = at.checked_add(12 + length).ok_or_else(broken)?;
        let chunk = bytes.get(at..end).ok_or_else(broken)?;
        if ![b"tEXt", b"zTXt", b"iTXt", b"eXIf", b"tIME"]
            .iter()
            .any(|k| kind == *k)
        {
            out.extend_from_slice(chunk);
        }
        if kind == b"IHDR" {
            if let Some(turn) = turn {
                let data = orientation_only(turn);
                out.extend_from_slice(&(data.len() as u32).to_be_bytes());
                let mut typed = b"eXIf".to_vec();
                typed.extend(data);
                out.extend_from_slice(&typed);
                out.extend_from_slice(&crc32(&typed).to_be_bytes());
            }
        }
        at = end;
    }
    Ok(out)
}

/// One WebP chunk: its name, its size and the data, padded to an even length.
fn webp_chunk(out: &mut Vec<u8>, name: &[u8], data: &[u8]) {
    out.extend_from_slice(name);
    out.extend_from_slice(&(data.len() as u32).to_le_bytes());
    out.extend_from_slice(data);
    out.resize(out.len() + data.len() % 2, 0);
}

fn webp(bytes: &[u8]) -> Result<Vec<u8>> {
    let turn = orientation(bytes);
    let mut out = b"RIFF\0\0\0\0WEBP".to_vec();
    let mut at = 12;
    // Only the extended form, announced by a VP8X chunk, may carry metadata.
    let mut extended = false;
    while at < bytes.len() {
        let header = bytes.get(at..at + 8).ok_or_else(broken)?;
        let length = u32::from_le_bytes([header[4], header[5], header[6], header[7]]) as usize;
        let data = bytes
            .get(at + 8..)
            .and_then(|rest| rest.get(..length))
            .ok_or_else(broken)?;
        match &header[..4] {
            b"EXIF" | b"XMP " => {}
            b"VP8X" => {
                extended = true;
                let mut data = data.to_vec();
                let flags = data.first_mut().ok_or_else(broken)?;
                // Says which metadata chunks follow: EXIF is 8 and XMP is 4.
                *flags &= !0x0c;
                if turn.is_some() {
                    *flags |= 0x08;
                }
                webp_chunk(&mut out, b"VP8X", &data);
            }
            name => webp_chunk(&mut out, name, data),
        }
        at += 8 + length + length % 2;
    }
    if let Some(turn) = turn.filter(|_| extended) {
        webp_chunk(&mut out, b"EXIF", &orientation_only(turn));
    }
    let size = (out.len() - 8) as u32;
    out[4..8].copy_from_slice(&size.to_le_bytes());
    Ok(out)
}

/// The same picture without its metadata.
pub fn strip(bytes: &[u8]) -> Result<Vec<u8>> {
    if bytes.starts_with(b"\xff\xd8") {
        jpeg(bytes)
    } else if bytes.starts_with(b"\x89PNG\r\n\x1a\n") {
        png(bytes)
    } else if bytes.starts_with(b"RIFF") && bytes.get(8..12) == Some(b"WEBP") {
        webp(bytes)
    } else {
        Err(Error::msg(
            "only JPEG, PNG and WebP pictures can be cleaned",
        ))
    }
}
