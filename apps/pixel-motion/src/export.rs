//! Writes the animation to files.

use crate::render::{frame, Cache};
use crate::scene::Scene;
use pixel_core::{Error, Result};
use pixel_media::{ffmpeg, images};
use std::path::{Path, PathBuf};

/// GIFs grow quickly: they are limited in size and frame rate.
const GIF_WIDTH: u32 = 640;
const GIF_FPS: u32 = 20;

pub fn gif(scene: &Scene, path: &Path) -> Result<PathBuf> {
    let path = path.with_extension("gif");
    let fps = scene.fps.min(GIF_FPS);
    let width = scene.width.min(GIF_WIDTH);
    let count = (scene.duration * fps as f32).round().max(1.0) as u32;
    if count > 600 {
        return Err(Error::msg(
            "a GIF of more than 30 seconds is too large; export MP4 instead",
        ));
    }
    let mut cache = Cache::default();
    let frames: Vec<_> = (0..count)
        .map(|i| frame(scene, &mut cache, i as f32 / fps as f32, width))
        .collect();
    images::save_gif(&frames, fps, &path)?;
    Ok(path)
}

pub fn mp4(scene: &Scene, path: &Path) -> Result<PathBuf> {
    let path = path.with_extension("mp4");
    let folder = std::env::temp_dir().join(format!(
        "pixel-motion-{}-{}",
        std::process::id(),
        path.file_stem().unwrap_or_default().to_string_lossy()
    ));
    std::fs::create_dir_all(&folder)?;
    let write = || -> Result<()> {
        let mut cache = Cache::default();
        for i in 0..scene.frames() {
            let picture = frame(scene, &mut cache, i as f32 / scene.fps as f32, scene.width);
            images::save_png(&picture, &folder.join(format!("frame-{i:05}.png")))?;
        }
        let size = (scene.width, scene.height);
        let Some(sound) = &scene.sound else {
            return ffmpeg::encode_frames(&folder, scene.fps, size, &path);
        };
        let silent = folder.join("silent.mp4");
        ffmpeg::encode_frames(&folder, scene.fps, size, &silent)?;
        let mut args: Vec<std::ffi::OsString> = vec!["-i".into(), ffmpeg::arg_path(&silent)];
        args.extend(["-i".into(), ffmpeg::arg_path(sound)]);
        // A short sound is followed by silence, a long one is cut.
        let length = format!("{:.3}", scene.frames() as f32 / scene.fps as f32);
        for a in [
            "-map", "0:v", "-map", "1:a:0", "-c:v", "copy", "-c:a", "aac", "-af", "apad", "-t",
            &length,
        ] {
            args.push(a.into());
        }
        args.push(ffmpeg::arg_path(&path));
        ffmpeg::run_job(&args)
    };
    let result = write();
    // The frames are only an intermediate step, also after a failure.
    let _ = std::fs::remove_dir_all(&folder);
    result.map(|()| path)
}

pub fn png(scene: &Scene, time: f32, path: &Path) -> Result<PathBuf> {
    let path = path.with_extension("png");
    let picture = frame(scene, &mut Cache::default(), time, scene.width);
    images::save_png(&picture, &path)?;
    Ok(path)
}
