//! Reads the size, channels and layer names of a Photoshop file. Only the
//! description is read, never the pixels.

#[derive(Debug, Clone, PartialEq)]
pub struct Psd {
    pub width: u32,
    pub height: u32,
    pub channels: u16,
    pub depth: u16,
    /// Bottom one first, as they are stored.
    pub layers: Vec<String>,
}

/// Reads forward and gives nothing once the file ends early.
struct Cursor<'a>(&'a [u8]);

impl<'a> Cursor<'a> {
    fn take(&mut self, n: u64) -> Option<&'a [u8]> {
        let n = usize::try_from(n).ok().filter(|&n| n <= self.0.len())?;
        let (head, rest) = self.0.split_at(n);
        self.0 = rest;
        Some(head)
    }

    fn number(&mut self, bytes: u64) -> Option<u64> {
        let read = self.take(bytes)?;
        Some(read.iter().fold(0, |n, &b| n << 8 | u64::from(b)))
    }
}

/// `data` may be only the start of the file: the layers it holds are listed.
pub fn read(data: &[u8]) -> Option<Psd> {
    let mut at = Cursor(data);
    if at.take(4)? != b"8BPS" {
        return None;
    }
    // Version 2 is the large format, with longer lengths.
    let version = at.number(2)?;
    let long = if version == 2 { 8 } else { 4 };
    at.take(6)?;
    let channels = at.number(2)? as u16;
    let height = at.number(4)? as u32;
    let width = at.number(4)? as u32;
    let depth = at.number(2)? as u16;
    at.take(2)?;
    let mut psd = Psd {
        width,
        height,
        channels,
        depth,
        layers: Vec::new(),
    };
    let _ = layers(&mut at, long, &mut psd.layers);
    Some(psd)
}

fn layers(at: &mut Cursor, long: u64, names: &mut Vec<String>) -> Option<()> {
    let colors = at.number(4)?;
    at.take(colors)?;
    let resources = at.number(4)?;
    at.take(resources)?;
    // The whole section, then the part about layers.
    if at.number(long)? == 0 || at.number(long)? == 0 {
        return None;
    }
    // Negative when the first channel holds the transparency.
    let count = (at.number(2)? as u16 as i16).unsigned_abs();
    for _ in 0..count {
        at.take(16)?;
        let channels = at.number(2)?;
        at.take(channels * (2 + long))?;
        at.take(12)?;
        let extra = at.number(4)?;
        let mut extra = Cursor(at.take(extra)?);
        let mask = extra.number(4)?;
        extra.take(mask)?;
        let ranges = extra.number(4)?;
        extra.take(ranges)?;
        let length = extra.number(1)?;
        names.push(String::from_utf8_lossy(extra.take(length)?).into_owned());
    }
    Some(())
}
