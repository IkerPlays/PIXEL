//! Non-destructive development: settings, and the picture they give.

use pixel_renderer::Raster;
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, Default, PartialEq, Serialize, Deserialize)]
pub enum Crop {
    #[default]
    Original,
    Square,
    Portrait,
    Classic,
    Wide,
}

impl Crop {
    pub const ALL: [(Crop, &'static str); 5] = [
        (Crop::Original, "Original"),
        (Crop::Square, "1:1"),
        (Crop::Portrait, "4:5"),
        (Crop::Classic, "3:2"),
        (Crop::Wide, "16:9"),
    ];

    fn ratio(self) -> Option<f32> {
        match self {
            Crop::Original => None,
            Crop::Square => Some(1.0),
            Crop::Portrait => Some(4.0 / 5.0),
            Crop::Classic => Some(3.0 / 2.0),
            Crop::Wide => Some(16.0 / 9.0),
        }
    }
}

/// Every slider is centred on zero, which changes nothing.
#[derive(Debug, Clone, Copy, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    /// Stops of light, -3 to 3.
    pub exposure: f32,
    pub contrast: f32,
    pub highlights: f32,
    pub shadows: f32,
    pub temperature: f32,
    pub tint: f32,
    pub saturation: f32,
    pub vibrance: f32,
    pub vignette: f32,
    pub sharpness: f32,
    pub monochrome: bool,
    pub crop: Crop,
    /// Where the cut sits, -1 to 1.
    pub crop_x: f32,
    pub crop_y: f32,
    /// Quarter turns clockwise.
    pub turns: u8,
    pub flipped: bool,
}

/// Named starting points.
pub fn presets() -> [(&'static str, Settings); 4] {
    let base = Settings::default();
    [
        (
            "Vivid",
            Settings {
                contrast: 0.15,
                vibrance: 0.4,
                saturation: 0.1,
                ..base
            },
        ),
        (
            "Warm",
            Settings {
                temperature: 0.35,
                shadows: 0.2,
                ..base
            },
        ),
        (
            "Black and white",
            Settings {
                monochrome: true,
                contrast: 0.2,
                ..base
            },
        ),
        (
            "Soft",
            Settings {
                contrast: -0.2,
                highlights: -0.3,
                shadows: 0.3,
                ..base
            },
        ),
    ]
}

impl Settings {
    /// Takes the look of `other`, keeping this photo's cut and turns.
    pub fn with_look(self, other: Settings) -> Settings {
        Settings {
            crop: self.crop,
            crop_x: self.crop_x,
            crop_y: self.crop_y,
            turns: self.turns,
            flipped: self.flipped,
            ..other
        }
    }

    /// The size after turning and cutting a `w` × `h` picture.
    pub fn size(&self, w: usize, h: usize) -> (usize, usize) {
        let (w, h) = if self.turns % 2 == 1 { (h, w) } else { (w, h) };
        match self.crop.ratio() {
            None => (w, h),
            Some(ratio) if w as f32 / h as f32 > ratio => {
                (((h as f32 * ratio).round() as usize).clamp(1, w), h)
            }
            Some(ratio) => (w, ((w as f32 / ratio).round() as usize).clamp(1, h)),
        }
    }

    fn geometry(&self, source: &Raster) -> Raster {
        let (sw, sh) = (source.width, source.height);
        let (tw, th) = if self.turns % 2 == 1 {
            (sh, sw)
        } else {
            (sw, sh)
        };
        let (w, h) = self.size(sw, sh);
        let offset = |spare: usize, at: f32| {
            (spare as f32 * (at.clamp(-1.0, 1.0) + 1.0) / 2.0).round() as usize
        };
        let (left, top) = (offset(tw - w, self.crop_x), offset(th - h, self.crop_y));
        let mut out = Raster::new(w, h);
        for y in 0..h {
            for x in 0..w {
                let mut tx = x + left;
                let ty = y + top;
                if self.flipped {
                    tx = tw - 1 - tx;
                }
                let (sx, sy) = match self.turns % 4 {
                    0 => (tx, ty),
                    1 => (ty, sh - 1 - tx),
                    2 => (sw - 1 - tx, sh - 1 - ty),
                    _ => (sw - 1 - ty, tx),
                };
                out.set_pixel(x, y, source.pixel(sx, sy));
            }
        }
        out
    }

    /// The same settings with exposure and contrast chosen so that the picture, as
    /// cropped, goes from nearly black to nearly white.
    pub fn auto(&self, source: &Raster) -> Settings {
        let image = self.geometry(source);
        let mut bins = [0usize; 256];
        for p in image.pixels.chunks_exact(4).filter(|p| p[3] > 0) {
            let luma = (u32::from(p[0]) * 77 + u32::from(p[1]) * 150 + u32::from(p[2]) * 29) >> 8;
            bins[luma.min(255) as usize] += 1;
        }
        // The level below which `part` of the pixels fall; a few specks are ignored.
        let total: usize = bins.iter().sum();
        let level = |part: f32| {
            let wanted = (total as f32 * part) as usize;
            let mut seen = 0;
            let found = bins.iter().position(|&n| {
                seen += n;
                seen > wanted
            });
            found.unwrap_or(255) as f32 / 255.0
        };
        let (low, high) = (level(0.005), level(0.995));
        // A picture of a single tone has nothing to stretch.
        if total == 0 || high - low < 0.02 {
            return *self;
        }
        let slope = (0.96 * (high + low) / (high - low)).clamp(0.85, 1.6);
        // The middle tone stays in the middle, also when the contrast hits its limit.
        let gain = 1.0 / (high + low);
        Settings {
            exposure: gain.log2().clamp(-1.5, 1.5),
            contrast: if slope > 1.0 {
                slope - 1.0
            } else {
                (slope - 1.0) / 0.6
            },
            ..*self
        }
    }

    /// The developed picture.
    pub fn apply(&self, source: &Raster) -> Raster {
        let mut out = self.geometry(source);
        let gain = self.exposure.exp2();
        let slope = 1.0 + self.contrast * if self.contrast > 0.0 { 1.0 } else { 0.6 };
        let shift = [
            self.temperature * 0.12 + self.tint * 0.05,
            -self.tint * 0.1,
            -self.temperature * 0.12 + self.tint * 0.05,
        ];
        let mut tables = [[0f32; 256]; 3];
        for (table, shift) in tables.iter_mut().zip(shift) {
            for (i, value) in table.iter_mut().enumerate() {
                let v = i as f32 / 255.0 * gain * (1.0 + shift);
                *value = (v - 0.5) * slope + 0.5;
            }
        }
        let (w, h) = (out.width, out.height);
        let (cx, cy) = (w as f32 / 2.0, h as f32 / 2.0);
        let corner = cx.hypot(cy);
        for y in 0..h {
            for x in 0..w {
                let [r, g, b, a] = out.pixel(x, y);
                let mut c = [
                    tables[0][usize::from(r)],
                    tables[1][usize::from(g)],
                    tables[2][usize::from(b)],
                ];
                let luma = |c: [f32; 3]| 0.299 * c[0] + 0.587 * c[1] + 0.114 * c[2];
                let light = luma(c).clamp(0.0, 1.0);
                let lift = self.shadows * 0.35 * (1.0 - light).powi(3)
                    + self.highlights * 0.35 * light.powi(3);
                c = c.map(|v| v + lift);
                let grey = luma(c);
                let chroma = c[0].max(c[1]).max(c[2]) - c[0].min(c[1]).min(c[2]);
                let mut colour = 1.0 + self.saturation + self.vibrance * (1.0 - chroma.min(1.0));
                if self.monochrome {
                    colour = 0.0;
                }
                c = c.map(|v| grey + (v - grey) * colour.max(0.0));
                if self.vignette != 0.0 {
                    let away = (x as f32 + 0.5 - cx).hypot(y as f32 + 0.5 - cy) / corner;
                    let shade = 1.0 - self.vignette * away * away * 0.8;
                    c = c.map(|v| v * shade);
                }
                let byte = |v: f32| (v.clamp(0.0, 1.0) * 255.0).round() as u8;
                out.set_pixel(x, y, [byte(c[0]), byte(c[1]), byte(c[2]), a]);
            }
        }
        if self.sharpness > 0.0 {
            sharpen(&mut out, self.sharpness);
        }
        out
    }
}

/// Unsharp mask against the four neighbours.
fn sharpen(image: &mut Raster, amount: f32) {
    let source = image.clone();
    for y in 1..image.height.saturating_sub(1) {
        for x in 1..image.width.saturating_sub(1) {
            let mut p = source.pixel(x, y);
            let around = [
                source.pixel(x - 1, y),
                source.pixel(x + 1, y),
                source.pixel(x, y - 1),
                source.pixel(x, y + 1),
            ];
            for i in 0..3 {
                let mean: f32 = around.iter().map(|n| f32::from(n[i])).sum::<f32>() / 4.0;
                let v = f32::from(p[i]) + (f32::from(p[i]) - mean) * amount * 1.5;
                p[i] = v.clamp(0.0, 255.0).round() as u8;
            }
            image.set_pixel(x, y, p);
        }
    }
}

/// How many pixels have each brightness, scaled so that the tallest bar is 1.
pub fn histogram(image: &Raster) -> [f32; 64] {
    let mut bins = [0u32; 64];
    for p in image.pixels.chunks_exact(4) {
        let luma = (u32::from(p[0]) * 77 + u32::from(p[1]) * 150 + u32::from(p[2]) * 29) >> 8;
        bins[(luma / 4).min(63) as usize] += 1;
    }
    let tallest = bins.iter().copied().max().unwrap_or(0).max(1);
    bins.map(|b| (b as f32 / tallest as f32).sqrt())
}
