//! The monitor: still frames while paused, a decoded stream while playing.

use pixel_media::editing::Session;
use pixel_media::ffmpeg::{self, VideoStream};
use pixel_media::timeline::Clip;
use pixel_media::MediaKind;
use pixel_renderer::Raster;
use pixel_ui::jobs::Job;
use std::collections::HashMap;
use std::path::PathBuf;

pub(crate) const WIDTH: usize = 640;
pub(crate) const HEIGHT: usize = 360;
const FPS: u32 = 24;

/// Identifies a picture: which file and which instant, in milliseconds.
type Key = (PathBuf, u64);

struct Stream {
    video: VideoStream,
    clip: Clip,
    /// Timeline position of the first frame and frames taken since.
    start: f64,
    taken: u64,
}

#[derive(Default)]
pub(crate) struct Preview {
    texture: Option<egui::TextureHandle>,
    shown: Option<Key>,
    job: Option<(Key, Job<Option<Raster>>)>,
    stream: Option<Stream>,
    /// No video is under the playhead.
    blank: bool,
    /// The frame as decoded, and the correction it is shown with.
    raw: Option<Raster>,
    grade: [f32; 3],
    shown_grade: [f32; 3],
    /// Images and titles, loaded once.
    stills: HashMap<PathBuf, Option<egui::TextureHandle>>,
}

/// The same correction the export applies.
fn graded(image: &Raster, [brightness, contrast, saturation]: [f32; 3]) -> Raster {
    let mut out = image.clone();
    for p in out.pixels.chunks_exact_mut(4) {
        let [r, g, b] = [p[0], p[1], p[2]].map(f32::from);
        let luma = 0.299 * r + 0.587 * g + 0.114 * b;
        let lifted = (luma - 128.0) * contrast + 128.0 + brightness * 255.0;
        for (channel, old) in p.iter_mut().zip([r, g, b]) {
            *channel = (lifted + (old - luma) * saturation).clamp(0.0, 255.0) as u8;
        }
    }
    out
}

fn upload(ctx: &egui::Context, name: &str, image: &Raster) -> egui::TextureHandle {
    let pixels =
        egui::ColorImage::from_rgba_unmultiplied([image.width, image.height], &image.pixels);
    ctx.load_texture(name, pixels, egui::TextureOptions::LINEAR)
}

impl Preview {
    fn set(&mut self, ctx: &egui::Context, image: Raster) {
        self.raw = Some(image);
        self.refresh(ctx);
    }

    fn refresh(&mut self, ctx: &egui::Context) {
        let Some(raw) = &self.raw else { return };
        let image = if self.grade == [0.0, 1.0, 1.0] {
            raw.clone()
        } else {
            graded(raw, self.grade)
        };
        self.shown_grade = self.grade;
        self.texture = Some(upload(ctx, "monitor", &image));
    }

    /// What to draw, bottom first, each with its opacity.
    pub(crate) fn pictures(&self, session: &Session) -> Vec<(egui::TextureHandle, f32)> {
        let time = session
            .playhead
            .min(session.timeline.duration() - 0.05)
            .max(0.0);
        let mut out = Vec::new();
        for clip in session.timeline.layers_at(time) {
            let Some(source) = session.sources.get(clip.source) else {
                continue;
            };
            let level = clip.level(time);
            if source.kind == MediaKind::Video {
                // A video covers everything below it.
                out.clear();
                if let Some(t) = self.texture.as_ref().filter(|_| !self.blank) {
                    out.push((t.clone(), level));
                }
            } else if let Some(Some(t)) = self.stills.get(&source.path) {
                out.push((t.clone(), level));
            }
        }
        out
    }

    pub(crate) fn update(&mut self, ctx: &egui::Context, session: &Session) {
        let playing = session.playing();
        // At the very end show the last frame rather than black.
        let time = session
            .playhead
            .min(session.timeline.duration() - 0.05)
            .max(0.0);
        let mut video = None;
        for clip in session.timeline.layers_at(time) {
            let Some(source) = session.sources.get(clip.source) else {
                continue;
            };
            if source.kind == MediaKind::Video {
                video = Some((clip, source));
            } else if !self.stills.contains_key(&source.path) {
                let texture = pixel_media::images::thumbnail(&source.path, WIDTH as u32)
                    .ok()
                    .map(|image| upload(ctx, "still", &image));
                self.stills.insert(source.path.clone(), texture);
                ctx.request_repaint();
            }
        }
        self.blank = video.is_none();
        let Some((clip, source)) = video else {
            self.stream = None;
            return;
        };
        self.grade = [clip.brightness, clip.contrast, clip.saturation];
        if self.grade != self.shown_grade {
            self.refresh(ctx);
        }
        if playing {
            let stale = self
                .stream
                .as_ref()
                .is_none_or(|s| s.clip != clip || (session.playhead - s.start) < 0.0);
            if stale {
                let from = clip.source_time(time);
                self.stream = VideoStream::open(&source.path, from, WIDTH, HEIGHT, FPS)
                    .ok()
                    .map(|video| Stream {
                        video,
                        clip,
                        start: time,
                        taken: 0,
                    });
            }
            if let Some(stream) = &mut self.stream {
                let wanted =
                    ((session.playhead - stream.start) * stream.clip.speed * f64::from(FPS)) as u64
                        + 1;
                let mut latest = None;
                while stream.taken < wanted {
                    let Some(frame) = stream.video.try_next() else {
                        break;
                    };
                    stream.taken += 1;
                    latest = Some(frame);
                }
                if let Some(frame) = latest {
                    self.shown = None;
                    self.set(ctx, frame);
                }
                ctx.request_repaint();
                return;
            }
        }
        self.stream = None;
        let at = clip.source_time(time);
        let key: Key = (source.path.clone(), (at * 1000.0) as u64);
        if let Some((pending, job)) = &self.job {
            match job.poll() {
                None => ctx.request_repaint_after(std::time::Duration::from_millis(30)),
                Some(result) => {
                    let pending = pending.clone();
                    self.job = None;
                    if let Some(Some(frame)) = result {
                        self.set(ctx, frame);
                    }
                    self.shown = Some(pending);
                    ctx.request_repaint();
                }
            }
        } else if self.shown.as_ref() != Some(&key) {
            let path = source.path.clone();
            let job = Job::spawn(move || ffmpeg::frame(&path, at, WIDTH, HEIGHT).ok());
            self.job = Some((key, job));
            ctx.request_repaint_after(std::time::Duration::from_millis(30));
        }
    }
}
