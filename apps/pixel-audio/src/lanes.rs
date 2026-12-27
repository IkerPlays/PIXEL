//! The timeline view: ruler, track lanes, clips and the playhead.

use crate::App;
use egui::{pos2, vec2, Color32, CursorIcon, Rect, Sense, Stroke, StrokeKind};
use pixel_media::timeline::{Clip, Source, Timeline};
use pixel_ui::media::{ruler, waveform};
use pixel_ui::Shell;

const LANE: f32 = 84.0;
const EDGE: f32 = 10.0;

#[derive(Debug, Clone, Copy, PartialEq)]
enum Part {
    Start,
    Body,
    End,
}

/// A clip being moved or trimmed.
pub(crate) struct Drag {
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

pub(crate) fn show(app: &mut App, ui: &mut egui::Ui, shell: &mut Shell) {
    // Room for the floating toolbar.
    ui.add_space(64.0);
    let accent = ui.visuals().selection.stroke.color;
    let view = ui.available_width();
    let content = ((app.timeline.duration() as f32 + 8.0) * app.pps).max(view);
    egui::ScrollArea::both()
        .auto_shrink([false, false])
        .scroll_source(
            egui::scroll_area::ScrollSource::SCROLL_BAR
                | egui::scroll_area::ScrollSource::MOUSE_WHEEL,
        )
        .show(ui, |ui| {
            if let Some(time) = ruler(ui, 8.0, app.pps, content) {
                app.seek(time);
            }
            let tracks = app.timeline.tracks.len();
            let (area, background) = ui.allocate_exact_size(
                vec2(content, tracks as f32 * (LANE + 6.0)),
                Sense::click_and_drag(),
            );
            let left = area.left() + 8.0;
            let time_at = |x: f32| (((x - left) / app.pps).max(0.0)) as f64;
            if background.clicked() {
                if let Some(p) = background.interact_pointer_pos() {
                    app.selected = None;
                    app.track = (((p.y - area.top()) / (LANE + 6.0)) as usize).min(tracks - 1);
                    app.seek(time_at(p.x));
                }
            }
            let visuals = ui.visuals().clone();
            for (t, track) in app.timeline.tracks.iter().enumerate() {
                let top = area.top() + t as f32 * (LANE + 6.0);
                let lane = Rect::from_min_size(pos2(area.left(), top), vec2(content, LANE));
                let active = ui
                    .ctx()
                    .animate_bool(ui.scope_id().with(("lane", t)), app.track == t);
                ui.painter()
                    .rect_filled(lane, 12.0, visuals.faint_bg_color.gamma_multiply(0.5));
                ui.painter()
                    .rect_filled(lane, 12.0, accent.gamma_multiply(0.07 * active));
                ui.painter().text(
                    pos2(ui.clip_rect().left() + 14.0, top + 6.0),
                    egui::Align2::LEFT_TOP,
                    &track.name,
                    egui::FontId::proportional(11.0),
                    visuals.weak_text_color(),
                );
            }
            clips(app, ui, area, left, accent);
            let x = left + app.playhead as f32 * app.pps;
            ui.painter()
                .vline(x, area.y_range(), Stroke::new(2.0, Color32::WHITE));
            ui.painter()
                .circle_filled(pos2(x, area.top()), 5.0, Color32::WHITE);
        });
    if app.sources.is_empty() {
        egui::Area::new(egui::Id::unique("pixel-audio-empty"))
            .fixed_pos(ui.min_rect().center() + vec2(0.0, 40.0))
            .pivot(egui::Align2::CENTER_CENTER)
            .show(ui.ctx(), |ui| {
                if pixel_ui::widgets::primary_button(ui, &shell.t("Import audio…")).clicked() {
                    shell.open_many("import", "Import audio…", pixel_media::AUDIO_EXTENSIONS);
                }
            });
    }
}

fn clips(app: &mut App, ui: &mut egui::Ui, area: Rect, left: f32, accent: Color32) {
    let pps = app.pps;
    let mut started = None;
    let mut released = false;
    for t in 0..app.timeline.tracks.len() {
        for c in 0..app.timeline.tracks[t].clips.len() {
            let clip = app.timeline.tracks[t].clips[c];
            let rect = Rect::from_min_size(
                pos2(
                    left + clip.start as f32 * pps,
                    area.top() + t as f32 * (LANE + 6.0) + 20.0,
                ),
                vec2((clip.length() as f32 * pps).max(4.0), LANE - 26.0),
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
                if let Some(drag) = &mut app.drag {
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
                waveform(painter, rect.shrink2(vec2(2.0, 6.0)), &reduced, accent);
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
        app.drag = started;
    }
    if let Some(drag) = &app.drag {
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
                let row = row.min(timeline.tracks.len() - 1);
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
        if let Some(drag) = app.drag.take() {
            if drag.before != app.timeline {
                app.remember(drag.before);
                app.refresh_voices();
            }
        }
    }
}
