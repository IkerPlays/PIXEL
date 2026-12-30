//! Seamless textures made of layers of patterns.

use pixel_renderer::Raster;
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum Pattern {
    #[default]
    Noise,
    Cells,
    Bricks,
    Checker,
    Waves,
}

impl Pattern {
    pub const ALL: [(Pattern, &'static str); 5] = [
        (Pattern::Noise, "Noise"),
        (Pattern::Cells, "Cells"),
        (Pattern::Bricks, "Bricks"),
        (Pattern::Checker, "Checker"),
        (Pattern::Waves, "Waves"),
    ];
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum Blend {
    #[default]
    Mix,
    Add,
    Multiply,
    Subtract,
}

impl Blend {
    pub const ALL: [(Blend, &'static str); 4] = [
        (Blend::Mix, "Mix"),
        (Blend::Add, "Add"),
        (Blend::Multiply, "Multiply"),
        (Blend::Subtract, "Subtract"),
    ];
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Layer {
    pub pattern: Pattern,
    pub blend: Blend,
    /// Repetitions across the texture; whole, so that the edges meet.
    pub scale: u32,
    /// Finer copies added to noise.
    pub detail: u32,
    pub amount: f32,
}

impl Layer {
    pub fn new(pattern: Pattern, scale: u32) -> Self {
        Self {
            pattern,
            blend: Blend::Mix,
            scale,
            detail: 4,
            amount: 1.0,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Material {
    pub layers: Vec<Layer>,
    pub seed: u32,
    /// Colors from the lowest height to the highest, three at least.
    pub colors: Vec<[u8; 3]>,
    /// How strong the slopes of the normal map are.
    pub relief: f32,
    /// Roughness of the lowest and highest points.
    pub roughness: [f32; 2],
}

impl Default for Material {
    fn default() -> Self {
        preset("Stone")
    }
}

pub const PRESETS: [&str; 5] = ["Stone", "Brick wall", "Wood", "Water", "Tiles"];

pub fn preset(name: &str) -> Material {
    let with = |mut layer: Layer, blend, amount| {
        layer.blend = blend;
        layer.amount = amount;
        layer
    };
    let (layers, colors, relief, roughness) = match name {
        "Brick wall" => (
            vec![
                Layer::new(Pattern::Bricks, 4),
                with(Layer::new(Pattern::Noise, 8), Blend::Multiply, 0.45),
            ],
            [[196, 190, 180], [128, 52, 40], [188, 92, 62]],
            5.0,
            [0.95, 0.8],
        ),
        "Wood" => (
            vec![
                Layer::new(Pattern::Waves, 6),
                with(Layer::new(Pattern::Noise, 3), Blend::Add, 0.35),
            ],
            [[84, 48, 26], [142, 90, 48], [186, 132, 76]],
            1.5,
            [0.5, 0.4],
        ),
        "Water" => (
            vec![
                Layer::new(Pattern::Cells, 5),
                with(Layer::new(Pattern::Noise, 4), Blend::Mix, 0.4),
            ],
            [[8, 52, 96], [24, 110, 158], [150, 214, 230]],
            2.0,
            [0.08, 0.15],
        ),
        "Tiles" => (
            vec![
                Layer::new(Pattern::Checker, 4),
                with(Layer::new(Pattern::Noise, 6), Blend::Mix, 0.2),
            ],
            [[40, 46, 60], [130, 140, 156], [232, 232, 226]],
            1.0,
            [0.25, 0.2],
        ),
        _ => (
            vec![
                Layer::new(Pattern::Noise, 4),
                with(Layer::new(Pattern::Cells, 6), Blend::Multiply, 0.6),
            ],
            [[52, 54, 60], [112, 112, 114], [186, 182, 172]],
            4.0,
            [0.9, 0.7],
        ),
    };
    Material {
        layers,
        seed: 1,
        colors: colors.to_vec(),
        relief,
        roughness,
    }
}

/// A number from 0 to 1 fixed by a point of the lattice.
fn hash(x: u32, y: u32, seed: u32) -> f32 {
    let mut h = x
        .wrapping_mul(0x8da6_b343)
        .wrapping_add(y.wrapping_mul(0xd816_3841))
        .wrapping_add(seed.wrapping_mul(0xcb1a_b31f));
    h ^= h >> 13;
    h = h.wrapping_mul(0x5bd1_e995);
    h ^= h >> 15;
    h as f32 / u32::MAX as f32
}

/// Smooth noise that repeats every `period` cells.
fn noise(x: f32, y: f32, period: u32, seed: u32) -> f32 {
    let (ix, iy) = (x.floor() as u32, y.floor() as u32);
    let (fx, fy) = (x.fract(), y.fract());
    let (sx, sy) = (fx * fx * (3.0 - 2.0 * fx), fy * fy * (3.0 - 2.0 * fy));
    let corner = |dx: u32, dy: u32| hash((ix + dx) % period, (iy + dy) % period, seed);
    let top = corner(0, 0) + (corner(1, 0) - corner(0, 0)) * sx;
    let bottom = corner(0, 1) + (corner(1, 1) - corner(0, 1)) * sx;
    top + (bottom - top) * sy
}

/// The height from 0 to 1 of a layer at (u, v), both from 0 to 1.
fn sample(layer: &Layer, u: f32, v: f32, seed: u32) -> f32 {
    let scale = layer.scale.clamp(1, 64);
    let (x, y) = (u * scale as f32, v * scale as f32);
    match layer.pattern {
        Pattern::Noise => {
            let (mut sum, mut total, mut weight) = (0.0, 0.0, 1.0);
            for octave in 0..layer.detail.clamp(1, 6) {
                let times = 1 << octave;
                sum += noise(
                    x * times as f32,
                    y * times as f32,
                    scale * times,
                    seed.wrapping_add(octave),
                ) * weight;
                total += weight;
                weight *= 0.5;
            }
            sum / total
        }
        Pattern::Cells => {
            // Distance to the nearest of one random point per cell.
            let (ix, iy) = (x.floor() as i64, y.floor() as i64);
            let mut nearest = f32::MAX;
            for dy in -1..=1 {
                for dx in -1..=1 {
                    let (cx, cy) = (ix + dx, iy + dy);
                    let wx = cx.rem_euclid(i64::from(scale)) as u32;
                    let wy = cy.rem_euclid(i64::from(scale)) as u32;
                    let px = cx as f32 + hash(wx, wy, seed);
                    let py = cy as f32 + hash(wx, wy, seed.wrapping_add(7));
                    nearest = nearest.min((px - x).hypot(py - y));
                }
            }
            nearest.min(1.0)
        }
        Pattern::Bricks => {
            // Two courses per repetition, the second moved half a brick.
            let row = y * 2.0;
            let x = x + if row.floor() as u32 % 2 == 1 {
                0.5
            } else {
                0.0
            };
            let edge =
                (x.fract().min(1.0 - x.fract()) * 2.0).min(row.fract().min(1.0 - row.fract()));
            (edge / 0.08).min(1.0)
        }
        Pattern::Checker => ((x * 2.0).floor() as u32 + (y * 2.0).floor() as u32) as f32 % 2.0,
        Pattern::Waves => {
            let bend = noise(x, y, scale, seed) * 0.6;
            0.5 + 0.5 * ((y + bend) * std::f32::consts::TAU).sin()
        }
    }
}

/// The height of every pixel of a square texture, row by row.
pub fn heights(material: &Material, size: usize) -> Vec<f32> {
    let mut out = vec![0.0f32; size * size];
    for (i, layer) in material.layers.iter().enumerate() {
        let seed = material.seed.wrapping_mul(31).wrapping_add(i as u32 * 101);
        let amount = layer.amount.clamp(0.0, 1.0);
        for (index, value) in out.iter_mut().enumerate() {
            let u = (index % size) as f32 / size as f32;
            let v = (index / size) as f32 / size as f32;
            let s = sample(layer, u, v, seed);
            // The first layer is the ground the others are applied to.
            let mixed = match layer.blend {
                _ if i == 0 => s,
                Blend::Mix => s,
                Blend::Add => *value + s - 0.5,
                Blend::Multiply => *value * s,
                Blend::Subtract => *value - s,
            };
            let weight = if i == 0 { 1.0 } else { amount };
            *value = (*value + (mixed - *value) * weight).clamp(0.0, 1.0);
        }
    }
    // Mixed layers rarely reach both ends; use the whole range.
    let low = out.iter().copied().fold(1.0, f32::min);
    let high = out.iter().copied().fold(0.0, f32::max);
    if high - low > 1e-3 {
        out.iter_mut().for_each(|v| *v = (*v - low) / (high - low));
    }
    out
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum Map {
    #[default]
    Color,
    Height,
    Normal,
    Roughness,
    /// How much light reaches each point: hollows are darker.
    Occlusion,
}

impl Map {
    pub const ALL: [(Map, &'static str, &'static str); 5] = [
        (Map::Color, "Color", "color"),
        (Map::Height, "Height", "height"),
        (Map::Normal, "Normal", "normal"),
        (Map::Roughness, "Roughness", "roughness"),
        (Map::Occlusion, "Occlusion", "occlusion"),
    ];
}

fn ramp(colors: &[[u8; 3]], at: f32) -> [u8; 3] {
    let last = colors.len().saturating_sub(1);
    if last == 0 {
        return colors.first().copied().unwrap_or([128; 3]);
    }
    let place = at.clamp(0.0, 1.0) * last as f32;
    let i = (place as usize).min(last - 1);
    let t = place - i as f32;
    std::array::from_fn(|c| {
        let (a, b) = (f32::from(colors[i][c]), f32::from(colors[i + 1][c]));
        (a + (b - a) * t).round() as u8
    })
}

/// The average height around every pixel, wrapping across the edges.
fn surroundings(height: &[f32], size: usize, radius: usize) -> Vec<f32> {
    let pass = |from: &[f32], step: usize, line: usize| {
        let mut out = vec![0.0; from.len()];
        let width = (2 * radius + 1) as f32;
        for row in 0..size {
            let index = |i: usize| row * line + (i % size) * step;
            let mut sum: f32 = (0..=2 * radius)
                .map(|i| from[index(i + size - radius % size)])
                .sum();
            for i in 0..size {
                out[index(i)] = sum / width;
                sum += from[index(i + radius + 1)] - from[index(i + size - radius % size)];
            }
        }
        out
    };
    pass(&pass(height, 1, size), size, 1)
}

pub fn render(material: &Material, map: Map, size: usize) -> Raster {
    let height = heights(material, size);
    let at = |x: usize, y: usize| height[(y % size) * size + x % size];
    let mut out = Raster::filled(size, size, [0, 0, 0, 255]);
    let gray = |v: f32| [(v.clamp(0.0, 1.0) * 255.0).round() as u8; 3];
    let around = if map == Map::Occlusion {
        surroundings(&height, size, (size / 32).max(1))
    } else {
        Vec::new()
    };
    for y in 0..size {
        for x in 0..size {
            let h = at(x, y);
            let rgb = match map {
                Map::Color => ramp(&material.colors, h),
                Map::Height => gray(h),
                Map::Roughness => {
                    let [low, high] = material.roughness;
                    gray(low + (high - low) * h)
                }
                // Lower than what surrounds it means less light.
                Map::Occlusion => {
                    let below = (around[y * size + x] - h).max(0.0);
                    gray(1.0 - below * material.relief * 0.6)
                }
                Map::Normal => {
                    // Slopes across the edges, so the map tiles too. Scaled to
                    // the size so every resolution has the same relief.
                    let k = material.relief * size as f32 / 256.0;
                    let dx = (at(x + size - 1, y) - at(x + 1, y)) * k;
                    let dy = (at(x, y + 1) - at(x, y + size - 1)) * k;
                    let length = (dx * dx + dy * dy + 1.0).sqrt();
                    [dx, dy, 1.0].map(|n| ((n / length * 0.5 + 0.5) * 255.0).round() as u8)
                }
            };
            out.set_pixel(x, y, [rgb[0], rgb[1], rgb[2], 255]);
        }
    }
    out
}
