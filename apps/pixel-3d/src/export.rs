//! Renders the animation to GIF or MP4.

use crate::render::photo;
use crate::scene::{Camera, Scene};
use pixel_core::{Error, Result};
use pixel_media::{ffmpeg, images};
use std::path::{Path, PathBuf};

const GIF_FPS: u32 = 20;
const VIDEO_FPS: u32 = 30;

pub fn gif(scene: &Scene, camera: &Camera, path: &Path) -> Result<PathBuf> {
    let path = path.with_extension("gif");
    let count = (scene.duration * GIF_FPS as f32).round().max(1.0) as u32;
    if count > 400 {
        return Err(Error::msg(
            "a GIF of more than 20 seconds is too large; export MP4 instead",
        ));
    }
    let frames: Vec<_> = (0..count)
        .map(|i| photo(scene, camera, 480, 270, i as f32 / GIF_FPS as f32))
        .collect();
    images::save_gif(&frames, GIF_FPS, &path)?;
    Ok(path)
}

pub fn mp4(scene: &Scene, camera: &Camera, path: &Path) -> Result<PathBuf> {
    let path = path.with_extension("mp4");
    let folder = std::env::temp_dir().join(format!(
        "pixel-3d-{}-{}",
        std::process::id(),
        path.file_stem().unwrap_or_default().to_string_lossy()
    ));
    std::fs::create_dir_all(&folder)?;
    let write = || -> Result<()> {
        let count = (scene.duration * VIDEO_FPS as f32).round().max(1.0) as u32;
        for i in 0..count {
            let picture = photo(scene, camera, 1280, 720, i as f32 / VIDEO_FPS as f32);
            images::save_png(&picture, &folder.join(format!("frame-{i:05}.png")))?;
        }
        ffmpeg::encode_frames(&folder, VIDEO_FPS, (1280, 720), &path)
    };
    let result = write();
    // The frames are only an intermediate step, also after a failure.
    let _ = std::fs::remove_dir_all(&folder);
    result.map(|()| path)
}
