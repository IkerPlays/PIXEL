//! The monitor: still frames while paused, a decoded stream while playing.

use pixel_media::editing::Session;
use pixel_media::ffmpeg::{self, VideoStream};
use pixel_media::timeline::Clip;
use pixel_media::MediaKind;
use pixel_renderer::Raster;
use pixel_ui::jobs::Job;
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
    /// Nothing is under the playhead.
    blank: bool,
}

impl Preview {
    fn set(&mut self, ctx: &egui::Context, image: &Raster) {
        let pixels =
            egui::ColorImage::from_rgba_unmultiplied([image.width, image.height], &image.pixels);
        match &mut self.texture {
            Some(t) => t.set(pixels, egui::TextureOptions::LINEAR),
            None => {
                self.texture =
                    Some(ctx.load_texture("monitor", pixels, egui::TextureOptions::LINEAR));
            }
        }
    }

    pub(crate) fn texture(&self) -> Option<&egui::TextureHandle> {
        self.texture.as_ref().filter(|_| !self.blank)
    }

    pub(crate) fn update(&mut self, ctx: &egui::Context, session: &Session) {
        let playing = session.playing();
        // At the very end show the last frame rather than black.
        let time = session
            .playhead
            .min(session.timeline.duration() - 0.05)
            .max(0.0);
        let visible = session.timeline.visible_at(time);
        self.blank = visible.is_none();
        let Some((clip, source)) =
            visible.and_then(|c| session.sources.get(c.source).map(|s| (c, s)))
        else {
            self.stream = None;
            return;
        };
        let moving = source.kind == MediaKind::Video;
        if playing && moving {
            let stale = self
                .stream
                .as_ref()
                .is_none_or(|s| s.clip != clip || (session.playhead - s.start) < 0.0);
            if stale {
                let from = clip.from + time - clip.start;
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
                let wanted = ((session.playhead - stream.start) * f64::from(FPS)) as u64 + 1;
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
                    self.set(ctx, &frame);
                }
                ctx.request_repaint();
                return;
            }
        }
        self.stream = None;
        let at = if moving {
            clip.from + time - clip.start
        } else {
            0.0
        };
        let key: Key = (source.path.clone(), (at * 1000.0) as u64);
        if let Some((pending, job)) = &self.job {
            match job.poll() {
                None => ctx.request_repaint_after(std::time::Duration::from_millis(30)),
                Some(result) => {
                    let pending = pending.clone();
                    self.job = None;
                    if let Some(Some(frame)) = result {
                        self.set(ctx, &frame);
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
