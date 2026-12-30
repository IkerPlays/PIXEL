//! The timeline view: ruler, track lanes, clips and the playhead.

use crate::media::{ruler, waveform};
use crate::Shell;
use egui::{pos2, vec2, Color32, CursorIcon, Rect, Sense, Stroke, StrokeKind};
use pixel_media::editing::Session;
use pixel_media::timeline::{Clip, Source, Timeline, TrackKind};
use pixel_media::MediaKind;

const LANE: f32 = 76.0;
const EDGE: f32 = 10.0;

#[derive(Debug, Clone, Copy, PartialEq)]
enum Part {
    Start,
    Body,
    End,
}

/// A clip being moved or trimmed.
struct Drag {
    part: Part,
    track: usize,
    clip: usize,
    /// The clip as it was when the drag started.
    origin: Clip,
    before: Timeline,
    moved: f32,
    rows: f32,
}

/// Moves `start` next to a neighbouring edge or zero when it is within `near` seconds.
fn snap(timeline: &Timeline, drag: &Drag, start: f64, near: f64) -> f64 {
    let length = drag.origin.length();
    let edges = timeline
        .tracks
        .iter()
        .enumerate()
        .flat_map(|(t, track)| {
            track
                .clips
                .iter()
                .enumerate()
                .filter(move |(c, _)| (t, *c) != (drag.track, drag.clip))
                .flat_map(|(_, c)| [c.start, c.end()])
        })
        .chain([0.0]);
    edges
        .flat_map(|e| [e, e - length])
        .filter(|s| (s - start).abs() <= near && *s >= 0.0)
        .min_by(|a, b| (a - start).abs().total_cmp(&(b - start).abs()))
        .unwrap_or(start)
}

/// Zoom and drag state of one timeline view.
pub struct TimelineView {
    /// Horizontal zoom in points per second.
    pps: f32,
    drag: Option<Drag>,
    /// The arrangement before the fade being adjusted.
    before_fade: Option<Timeline>,
}

impl Default for TimelineView {
    fn default() -> Self {
        Self {
            pps: 80.0,
            drag: None,
            before_fade: None,
        }
    }
}

impl TimelineView {
    pub fn zoom(&mut self, factor: f32) {
        self.pps = (self.pps * factor).clamp(4.0, 600.0);
    }

    /// Volume, fades and, for pictures, colour of the selected clip.
    pub fn clip_properties(&mut self, ui: &mut egui::Ui, session: &mut Session, shell: &Shell) {
        let before = session.timeline.clone();
        let mut speed = None;
        let mut close_gap = false;
        let mut dissolve = false;
        let joins = session.before_selected().is_some()
            && session.selected.is_some_and(|(t, _)| {
                session.timeline.tracks.get(t).map(|t| t.kind) == Some(TrackKind::Video)
            });
        let clip = session
            .selected
            .and_then(|(t, c)| session.timeline.tracks.get_mut(t)?.clips.get_mut(c));
        if let Some(clip) = clip {
            let source = session.sources.get(clip.source);
            let kind = source.map(|s| s.kind);
            let percent = |v: f32| format!("{:.0}%", v * 100.0);
            if let Some(source) = source.filter(|s| !s.peaks.is_empty()) {
                crate::widgets::slider(
                    ui,
                    &shell.t("Clip volume"),
                    &mut clip.volume,
                    0.0..=4.0,
                    false,
                    percent,
                );
                if ui.button(shell.t("Normalize")).clicked() {
                    let at = |t: f64| (t * Source::PEAKS_PER_SECOND) as usize;
                    let end = at(clip.to).min(source.peaks.len());
                    let peak = source.peaks[at(clip.from).min(end)..end]
                        .iter()
                        .fold(0.0_f32, |a, b| a.max(*b));
                    if peak > 0.001 {
                        clip.volume = (0.97 / peak).min(4.0);
                    }
                }
            }
            if kind != Some(MediaKind::Audio) {
                use crate::widgets::slider;
                slider(
                    ui,
                    &shell.t("Brightness"),
                    &mut clip.brightness,
                    -0.5..=0.5,
                    false,
                    |v| format!("{:+.0}", v * 100.0),
                );
                slider(
                    ui,
                    &shell.t("Contrast"),
                    &mut clip.contrast,
                    0.5..=2.0,
                    false,
                    percent,
                );
                slider(
                    ui,
                    &shell.t("Saturation"),
                    &mut clip.saturation,
                    0.0..=2.0,
                    false,
                    percent,
                );
            }
            if kind != Some(MediaKind::Image) {
                let mut times = clip.speed as f32;
                let changed = crate::widgets::slider(
                    ui,
                    &shell.t("Speed"),
                    &mut times,
                    0.25..=4.0,
                    true,
                    |v| format!("{v:.2}×"),
                )
                .changed();
                if changed {
                    speed = Some(f64::from(times));
                }
            }
            close_gap = ui.button(shell.t("Delete and close gap")).clicked();
            if joins {
                dissolve = ui.button(shell.t("Dissolve with previous")).clicked();
            }
            let longest = clip.length().min(10.0) as f32;
            for (label, value) in [
                ("Fade in", &mut clip.fade_in),
                ("Fade out", &mut clip.fade_out),
            ] {
                let mut seconds = *value as f32;
                crate::widgets::slider(
                    ui,
                    &shell.t(label),
                    &mut seconds,
                    0.0..=longest,
                    false,
                    |v| format!("{v:.1} s"),
                );
                if seconds != *value as f32 {
                    *value = f64::from(seconds);
                }
            }
        }
        if close_gap {
            session.ripple_delete();
            return;
        }
        if dissolve {
            session.dissolve(1.0);
            return;
        }
        // Applied to the whole track, so that the following clips move along.
        if let (Some(speed), Some((t, c))) = (speed, session.selected) {
            session.timeline.set_speed(t, c, speed);
        }
        if session.timeline != before {
            self.before_fade.get_or_insert(before);
            session.refresh_voices();
        }
        // One drag of the slider is one undo step.
        if !ui.input(|i| i.pointer.any_down()) {
            if let Some(before) = self.before_fade.take() {
                session.remember(before);
            }
        }
    }

    pub fn show(&mut self, ui: &mut egui::Ui, session: &mut Session) {
        let accent = ui.visuals().selection.stroke.color;
        let view = ui.available_width();
        let content = ((session.timeline.duration() as f32 + 8.0) * self.pps).max(view);
        egui::ScrollArea::both()
            .auto_shrink([false, false])
            .scroll_source(
                egui::scroll_area::ScrollSource::SCROLL_BAR
                    | egui::scroll_area::ScrollSource::MOUSE_WHEEL,
            )
            .show(ui, |ui| {
                if let Some(time) = ruler(ui, 8.0, self.pps, content) {
                    session.seek(time);
                }
                let tracks = session.timeline.tracks.len();
                let (area, background) = ui.allocate_exact_size(
                    vec2(content, tracks as f32 * (LANE + 6.0)),
                    Sense::click_and_drag(),
                );
                let left = area.left() + 8.0;
                if background.clicked() {
                    if let Some(p) = background.interact_pointer_pos() {
                        session.selected = None;
                        let row = ((p.y - area.top()) / (LANE + 6.0)) as usize;
                        session.track = row.min(tracks.saturating_sub(1));
                        session.seek(((p.x - left) / self.pps).max(0.0) as f64);
                    }
                }
                let visuals = ui.visuals().clone();
                for (t, track) in session.timeline.tracks.iter().enumerate() {
                    let top = area.top() + t as f32 * (LANE + 6.0);
                    let lane = Rect::from_min_size(pos2(area.left(), top), vec2(content, LANE));
                    let active = ui
                        .ctx()
                        .animate_bool(ui.scope_id().with(("lane", t)), session.track == t);
                    let painter = ui.painter();
                    painter.rect_filled(lane, 12.0, visuals.faint_bg_color.gamma_multiply(0.5));
                    painter.rect_filled(lane, 12.0, accent.gamma_multiply(0.07 * active));
                    painter.text(
                        pos2(ui.clip_rect().left() + 14.0, top + 6.0),
                        egui::Align2::LEFT_TOP,
                        &track.name,
                        egui::FontId::proportional(11.0),
                        visuals.weak_text_color(),
                    );
                }
                self.clips(ui, session, area, left, accent);
                let x = left + session.playhead as f32 * self.pps;
                let line = visuals.text_color();
                ui.painter()
                    .vline(x, area.y_range(), Stroke::new(2.0, line));
                ui.painter().circle_filled(pos2(x, area.top()), 5.0, line);
            });
    }

    fn clips(
        &mut self,
        ui: &mut egui::Ui,
        app: &mut Session,
        area: Rect,
        left: f32,
        accent: Color32,
    ) {
        let pps = self.pps;
        let mut started = None;
        let mut released = false;
        for t in 0..app.timeline.tracks.len() {
            for c in 0..app.timeline.tracks[t].clips.len() {
                let clip = app.timeline.tracks[t].clips[c];
                let rect = Rect::from_min_size(
                    pos2(
                        left + clip.start as f32 * pps,
                        area.top() + t as f32 * (LANE + 6.0) + 19.0,
                    ),
                    vec2((clip.length() as f32 * pps).max(4.0), LANE - 24.0),
                );
                let id = ui.scope_id().with(("clip", t, c));
                let response = ui.interact(rect, id, Sense::click_and_drag());
                let name = app.sources.get(clip.source).map_or("", |s| s.name.as_str());
                response.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, name));
                let part = response.hover_pos().map(|p| {
                    let edge = EDGE.min(rect.width() / 3.0);
                    if p.x < rect.left() + edge {
                        Part::Start
                    } else if p.x > rect.right() - edge {
                        Part::End
                    } else {
                        Part::Body
                    }
                });
                match part {
                    Some(Part::Start | Part::End) => {
                        ui.ctx().set_cursor_icon(CursorIcon::ResizeHorizontal);
                    }
                    Some(Part::Body) => ui.ctx().set_cursor_icon(CursorIcon::Grab),
                    None => {}
                }
                if response.clicked() || response.drag_started() {
                    app.selected = Some((t, c));
                    app.track = t;
                }
                if response.drag_started() {
                    // Where the press happened, not where the pointer is now.
                    let press = ui.input(|i| i.pointer.press_origin());
                    let edge = EDGE.min(rect.width() / 3.0);
                    let part = press.map_or(Part::Body, |p| {
                        if p.x < rect.left() + edge {
                            Part::Start
                        } else if p.x > rect.right() - edge {
                            Part::End
                        } else {
                            Part::Body
                        }
                    });
                    started = Some(Drag {
                        part,
                        track: t,
                        clip: c,
                        origin: clip,
                        before: app.timeline.clone(),
                        moved: response.total_drag_delta().map_or(0.0, |d| d.x),
                        rows: 0.0,
                    });
                }
                if response.dragged() {
                    if let Some(drag) = &mut self.drag {
                        if let Some(total) = response.total_drag_delta() {
                            drag.moved = total.x;
                            drag.rows = total.y / (LANE + 6.0);
                        }
                    }
                }
                released |= response.drag_stopped();

                let selected = app.selected == Some((t, c));
                let hover = ui
                    .ctx()
                    .animate_bool(id.with("hover"), response.hovered() || selected);
                let painter = ui.painter();
                painter.rect_filled(rect, 9.0, accent.gamma_multiply(0.22 + 0.12 * hover));
                if let Some(source) = app.sources.get(clip.source) {
                    let per_second = Source::PEAKS_PER_SECOND;
                    let from = ((clip.from * per_second) as usize).min(source.peaks.len());
                    let to = ((clip.to * per_second) as usize).clamp(from, source.peaks.len());
                    let peaks = &source.peaks[from..to];
                    // One bar every two points is enough, whatever the zoom.
                    let bars = ((rect.width() / 2.0) as usize).clamp(1, 2000);
                    let chunk = peaks.len().div_ceil(bars).max(1);
                    let reduced: Vec<f32> = peaks
                        .chunks(chunk)
                        .map(|p| p.iter().copied().fold(0.0, f32::max))
                        .collect();
                    if !source.peaks.is_empty() {
                        waveform(painter, rect.shrink2(vec2(2.0, 6.0)), &reduced, accent);
                    }
                    painter.with_clip_rect(rect).text(
                        rect.min + vec2(8.0, 4.0),
                        egui::Align2::LEFT_TOP,
                        &source.name,
                        egui::FontId::proportional(11.0),
                        Color32::WHITE,
                    );
                }
                painter.rect_stroke(
                    rect,
                    9.0,
                    Stroke::new(1.0 + hover, accent.gamma_multiply(0.5 + 0.5 * hover)),
                    StrokeKind::Inside,
                );
            }
        }
        if started.is_some() {
            self.drag = started;
        }
        if let Some(drag) = &self.drag {
            let delta = (drag.moved / pps) as f64;
            let mut timeline = drag.before.clone();
            let duration = app
                .sources
                .get(drag.origin.source)
                .map_or(drag.origin.to, |s| s.duration);
            let mut selected = (drag.track, drag.clip);
            match drag.part {
                Part::Start => timeline.tracks[drag.track].clips[drag.clip].trim_start(delta),
                Part::End => timeline.tracks[drag.track].clips[drag.clip].trim_end(delta, duration),
                Part::Body => {
                    let start = (drag.origin.start + delta).max(0.0);
                    let start = snap(&drag.before, drag, start, (8.0 / pps) as f64);
                    let row = (drag.track as f32 + drag.rows).round().max(0.0) as usize;
                    let mut row = row.min(timeline.tracks.len() - 1);
                    // Sound has no picture and pictures have no sound.
                    let kind = app.sources.get(drag.origin.source).map(|s| s.kind);
                    let fits = match timeline.tracks[row].kind {
                        TrackKind::Video => kind != Some(MediaKind::Audio),
                        TrackKind::Audio => kind != Some(MediaKind::Image),
                    };
                    if !fits {
                        row = drag.track;
                    }
                    let mut clip = timeline.tracks[drag.track].clips.remove(drag.clip);
                    clip.start = start;
                    timeline.tracks[row].clips.push(clip);
                    // Keep the order stable when the clip stays on its track.
                    if row == drag.track {
                        let clip = timeline.tracks[row].clips.pop().expect("just pushed");
                        timeline.tracks[row].clips.insert(drag.clip, clip);
                    } else {
                        selected = (row, timeline.tracks[row].clips.len() - 1);
                    }
                }
            }
            app.timeline = timeline;
            app.selected = Some(selected);
            app.track = selected.0;
        }
        if released {
            if let Some(drag) = self.drag.take() {
                if drag.before != app.timeline {
                    app.remember(drag.before);
                }
            }
        }
    }
}
