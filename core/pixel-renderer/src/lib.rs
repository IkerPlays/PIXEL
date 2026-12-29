//! CPU raster engine shared by the drawing applications: layers, compositing,
//! brush strokes and undo history. Presentation on screen is GPU accelerated (wgpu),
//! which itself falls back to software adapters when there is no GPU.

pub mod compose;
mod document;
mod raster;
mod shapes;
mod text;

pub use document::{Document, History, Layer, Stroke};
pub use raster::{BlendMode, Brush, Raster, Rect};
pub use shapes::{flood_fill, flood_fill_within, Shape};
pub use text::{text, text_width};

/// Description of the adapter that presents the canvas.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Capabilities {
    pub adapter: String,
    pub backend: String,
    pub hardware_accelerated: bool,
    pub max_texture_side: u32,
}

impl Capabilities {
    pub fn cpu_only() -> Self {
        Self {
            adapter: "CPU".into(),
            backend: "software".into(),
            hardware_accelerated: false,
            max_texture_side: 8192,
        }
    }
}
