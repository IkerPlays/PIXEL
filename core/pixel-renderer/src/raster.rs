use serde::{Deserialize, Serialize};

/// Half-open integer rectangle in canvas pixels.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Rect {
    pub x0: usize,
    pub y0: usize,
    pub x1: usize,
    pub y1: usize,
}

impl Rect {
    pub fn width(&self) -> usize {
        self.x1 - self.x0
    }
    pub fn height(&self) -> usize {
        self.y1 - self.y0
    }
    pub fn union(self, other: Rect) -> Rect {
        Rect {
            x0: self.x0.min(other.x0),
            y0: self.y0.min(other.y0),
            x1: self.x1.max(other.x1),
            y1: self.y1.max(other.y1),
        }
    }
}

/// Straight-alpha RGBA8 image.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Raster {
    pub width: usize,
    pub height: usize,
    pub pixels: Vec<u8>,
}

impl Raster {
    /// Largest supported side; keeps a layer under 256 MiB.
    pub const MAX_SIDE: usize = 8192;

    pub fn new(width: usize, height: usize) -> Self {
        let width = width.clamp(1, Self::MAX_SIDE);
        let height = height.clamp(1, Self::MAX_SIDE);
        Self {
            width,
            height,
            pixels: vec![0; width * height * 4],
        }
    }

    pub fn filled(width: usize, height: usize, color: [u8; 4]) -> Self {
        let mut r = Self::new(width, height);
        for px in r.pixels.chunks_exact_mut(4) {
            px.copy_from_slice(&color);
        }
        r
    }

    /// Returns `None` when the buffer length does not match the dimensions.
    pub fn from_rgba(width: usize, height: usize, pixels: Vec<u8>) -> Option<Self> {
        (width > 0
            && height > 0
            && width <= Self::MAX_SIDE
            && height <= Self::MAX_SIDE
            && pixels.len() == width * height * 4)
            .then_some(Self {
                width,
                height,
                pixels,
            })
    }

    /// A copy made smaller, if needed, to fit in `width` × `height` keeping its
    /// shape. Each new pixel is the average of the ones it stands for.
    pub fn fitted(&self, width: usize, height: usize) -> Raster {
        if self.width <= width && self.height <= height {
            return self.clone();
        }
        let scale = (width as f64 / self.width as f64).min(height as f64 / self.height as f64);
        let w = ((self.width as f64 * scale).round() as usize).clamp(1, width.max(1));
        let h = ((self.height as f64 * scale).round() as usize).clamp(1, height.max(1));
        let mut out = Raster::new(w, h);
        for y in 0..h {
            for x in 0..w {
                let (x0, x1) = (x * self.width / w, (x + 1) * self.width / w);
                let (y0, y1) = (y * self.height / h, (y + 1) * self.height / h);
                let mut sum = [0u32; 4];
                let mut count = 0;
                for sy in y0..y1.max(y0 + 1) {
                    for sx in x0..x1.max(x0 + 1) {
                        for (s, v) in sum.iter_mut().zip(self.pixel(sx, sy)) {
                            *s += u32::from(v);
                        }
                        count += 1;
                    }
                }
                out.set_pixel(x, y, sum.map(|s| (s / count) as u8));
            }
        }
        out
    }

    pub fn full_rect(&self) -> Rect {
        Rect {
            x0: 0,
            y0: 0,
            x1: self.width,
            y1: self.height,
        }
    }

    pub fn pixel(&self, x: usize, y: usize) -> [u8; 4] {
        let i = (y * self.width + x) * 4;
        self.pixels[i..i + 4].try_into().expect("4 bytes")
    }

    pub fn set_pixel(&mut self, x: usize, y: usize, color: [u8; 4]) {
        let i = (y * self.width + x) * 4;
        self.pixels[i..i + 4].copy_from_slice(&color);
    }

    pub fn copy_rect(&self, r: Rect) -> Vec<u8> {
        let mut out = Vec::with_capacity(r.width() * r.height() * 4);
        for y in r.y0..r.y1 {
            let start = (y * self.width + r.x0) * 4;
            out.extend_from_slice(&self.pixels[start..start + r.width() * 4]);
        }
        out
    }

    pub fn paste_rect(&mut self, r: Rect, data: &[u8]) {
        let row = r.width() * 4;
        for (i, y) in (r.y0..r.y1).enumerate() {
            let start = (y * self.width + r.x0) * 4;
            self.pixels[start..start + row].copy_from_slice(&data[i * row..(i + 1) * row]);
        }
    }

    /// Draws `other` at the top-left corner, clipping to this image.
    pub fn blit(&mut self, other: &Raster) {
        let w = self.width.min(other.width) * 4;
        for y in 0..self.height.min(other.height) {
            let dst = y * self.width * 4;
            let src = y * other.width * 4;
            self.pixels[dst..dst + w].copy_from_slice(&other.pixels[src..src + w]);
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum BlendMode {
    #[default]
    Normal,
    Multiply,
    Screen,
    Overlay,
    Darken,
    Lighten,
    Add,
}

impl BlendMode {
    pub const ALL: [BlendMode; 7] = [
        BlendMode::Normal,
        BlendMode::Multiply,
        BlendMode::Screen,
        BlendMode::Overlay,
        BlendMode::Darken,
        BlendMode::Lighten,
        BlendMode::Add,
    ];

    fn mix(self, src: f32, dst: f32) -> f32 {
        match self {
            BlendMode::Normal => src,
            BlendMode::Multiply => src * dst,
            BlendMode::Screen => src + dst - src * dst,
            // Multiply in the shadows of what is below, screen in its lights.
            BlendMode::Overlay if dst <= 0.5 => 2.0 * src * dst,
            BlendMode::Overlay => 1.0 - 2.0 * (1.0 - src) * (1.0 - dst),
            BlendMode::Darken => src.min(dst),
            BlendMode::Lighten => src.max(dst),
            BlendMode::Add => (src + dst).min(1.0),
        }
    }
}

/// Source-over compositing of one straight-alpha pixel with a blend mode.
pub(crate) fn composite(dst: &mut [u8], src: [u8; 4], opacity: f32, mode: BlendMode) {
    let sa = src[3] as f32 / 255.0 * opacity;
    if sa <= 0.0 {
        return;
    }
    let da = dst[3] as f32 / 255.0;
    let out = sa + da * (1.0 - sa);
    for c in 0..3 {
        let s = src[c] as f32 / 255.0;
        let d = dst[c] as f32 / 255.0;
        let mixed = (1.0 - da) * s + da * mode.mix(s, d);
        let value = (mixed * sa + d * da * (1.0 - sa)) / out;
        dst[c] = (value * 255.0 + 0.5) as u8;
    }
    dst[3] = (out * 255.0 + 0.5) as u8;
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Brush {
    /// Diameter in pixels.
    pub size: f32,
    pub color: [u8; 4],
    /// 0 = very soft edge, 1 = hard edge.
    pub hardness: f32,
    pub opacity: f32,
    pub eraser: bool,
}

impl Default for Brush {
    fn default() -> Self {
        Self {
            size: 12.0,
            color: [20, 20, 24, 255],
            hardness: 0.85,
            opacity: 1.0,
            eraser: false,
        }
    }
}
