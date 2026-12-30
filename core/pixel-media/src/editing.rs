//! An editing session on a timeline: selection, undo history and playback.
//! PIXEL Audio and PIXEL Video are built on it.

use crate::playback::Transport;
use crate::timeline::{Source, Timeline, Track, TrackKind};

const UNDO_LIMIT: usize = 100;

#[derive(Default)]
pub struct Session {
    pub timeline: Timeline,
    pub sources: Vec<Source>,
    /// Selected track and clip.
    pub selected: Option<(usize, usize)>,
    /// Track that receives new clips.
    pub track: usize,
    pub playhead: f64,
    undo: Vec<Timeline>,
    redo: Vec<Timeline>,
    transport: Option<Transport>,
    saved: Timeline,
}

impl Session {
    pub fn new(timeline: Timeline) -> Self {
        Self {
            saved: timeline.clone(),
            timeline,
            ..Self::default()
        }
    }

    pub fn unsaved(&self) -> bool {
        self.timeline != self.saved
    }

    pub fn mark_saved(&mut self) {
        self.saved = self.timeline.clone();
    }

    pub fn playing(&self) -> bool {
        self.transport.is_some()
    }

    pub fn can_undo(&self) -> bool {
        !self.undo.is_empty()
    }

    pub fn can_redo(&self) -> bool {
        !self.redo.is_empty()
    }

    /// Records the arrangement as it was before a change, so that it can be undone.
    pub fn remember(&mut self, before: Timeline) {
        self.undo.push(before);
        if self.undo.len() > UNDO_LIMIT {
            self.undo.remove(0);
        }
        self.redo.clear();
        self.refresh_voices();
    }

    /// Applies an edit as one undoable step, if it changes something.
    pub fn edit(&mut self, change: impl FnOnce(&mut Self)) {
        let before = self.timeline.clone();
        change(self);
        if self.timeline != before {
            self.remember(before);
        }
    }

    fn step(&mut self, forward: bool) {
        let (from, to) = if forward {
            (&mut self.redo, &mut self.undo)
        } else {
            (&mut self.undo, &mut self.redo)
        };
        if let Some(previous) = from.pop() {
            to.push(std::mem::replace(&mut self.timeline, previous));
            self.selected = None;
            self.track = self.track.min(self.timeline.tracks.len().saturating_sub(1));
            self.refresh_voices();
        }
    }

    pub fn undo(&mut self) {
        self.step(false);
    }

    pub fn redo(&mut self) {
        self.step(true);
    }

    /// Lets a running playback hear the current arrangement.
    pub fn refresh_voices(&mut self) {
        if let Some(transport) = &self.transport {
            transport.set_voices(self.timeline.voices(&self.sources));
        }
    }

    /// Starts or pauses. Returns why there is no sound, if the device failed.
    pub fn toggle_play(&mut self) -> Option<String> {
        if self.transport.take().is_some() {
            return None;
        }
        if self.playhead >= self.timeline.duration() {
            self.playhead = 0.0;
        }
        self.start()
    }

    fn start(&mut self) -> Option<String> {
        let voices = self.timeline.voices(&self.sources);
        let (transport, problem) = Transport::start(voices, self.playhead);
        self.transport = Some(transport);
        problem
    }

    pub fn stop(&mut self) {
        self.transport = None;
        self.playhead = 0.0;
    }

    pub fn seek(&mut self, time: f64) {
        self.playhead = time.max(0.0);
        if self.transport.take().is_some() {
            self.start();
        }
    }

    /// Moves the playhead with the playback. True while playing.
    pub fn tick(&mut self) -> bool {
        let Some(transport) = &self.transport else {
            return false;
        };
        self.playhead = transport.position();
        if self.playhead >= self.timeline.duration() {
            self.playhead = self.timeline.duration();
            self.transport = None;
        }
        true
    }

    /// Cuts the selected clip at the playhead.
    pub fn split(&mut self) {
        if let Some((track, clip)) = self.selected {
            let time = self.playhead;
            self.edit(|s| {
                s.timeline.split(track, clip, time);
            });
        }
    }

    pub fn delete(&mut self) {
        if let Some((track, clip)) = self.selected.take() {
            self.edit(|s| {
                if let Some(t) = s.timeline.tracks.get_mut(track) {
                    if clip < t.clips.len() {
                        t.clips.remove(clip);
                    }
                }
            });
        }
    }

    /// Deletes the selected clip and pulls the later ones of its track back.
    pub fn ripple_delete(&mut self) {
        if let Some((track, clip)) = self.selected.take() {
            self.edit(|s| {
                let Some(t) = s.timeline.tracks.get_mut(track) else {
                    return;
                };
                if clip >= t.clips.len() {
                    return;
                }
                let gone = t.clips.remove(clip);
                for other in &mut t.clips {
                    if other.start >= gone.end() - 1e-6 {
                        other.start -= gone.length();
                    }
                }
            });
        }
    }

    /// The video clip that ends where the selected one begins.
    pub fn before_selected(&self) -> Option<(usize, usize)> {
        let (track, clip) = self.selected?;
        let start = self.timeline.tracks.get(track)?.clips.get(clip)?.start;
        let videos = self.timeline.tracks.iter().enumerate();
        videos
            .filter(|(_, t)| t.kind == TrackKind::Video)
            .flat_map(|(t, track)| track.clips.iter().enumerate().map(move |c| (t, c)))
            .find(|(_, (_, c))| (c.end() - start).abs() < 0.05)
            .map(|(t, (c, _))| (t, c))
    }

    /// Cross dissolve: the selected video clip starts `seconds` earlier, over
    /// the one before it, and the later video clips move along.
    pub fn dissolve(&mut self, seconds: f64) {
        let (Some((track, clip)), Some((from_track, from))) =
            (self.selected, self.before_selected())
        else {
            return;
        };
        self.edit(|s| {
            let mut incoming = s.timeline.tracks[track].clips[clip];
            let outgoing = s.timeline.tracks[from_track].clips[from];
            let overlap = seconds
                .min(incoming.length() / 2.0)
                .min(outgoing.length() / 2.0);
            let old = incoming.start;
            let videos = s.timeline.tracks.iter_mut();
            // Titles stay where they are.
            for t in videos.filter(|t| t.kind == TrackKind::Video && !t.name.starts_with("Titles"))
            {
                for c in t.clips.iter_mut().filter(|c| c.start >= old - 0.001) {
                    c.start -= overlap;
                }
            }
            incoming.start = old - overlap;
            // Later tracks cover earlier ones, so whichever is on top fades.
            if from_track > track {
                s.timeline.tracks[from_track].clips[from].fade_out = overlap;
                s.timeline.tracks[track].clips[clip] = incoming;
                return;
            }
            incoming.fade_in = overlap;
            s.timeline.tracks[track].clips.remove(clip);
            let above = from_track + 1;
            let free = s.timeline.tracks.get(above).is_some_and(|t| {
                t.kind == TrackKind::Video
                    && !t.name.starts_with("Titles")
                    && t.clips
                        .iter()
                        .all(|c| c.end() <= incoming.start || c.start >= incoming.end())
            });
            if !free {
                let n = 1 + s
                    .timeline
                    .tracks
                    .iter()
                    .filter(|t| t.name.starts_with("Video"))
                    .count();
                let new = Track::new(format!("Video {n}"), TrackKind::Video);
                s.timeline.tracks.insert(above, new);
                if s.track >= above {
                    s.track += 1;
                }
            }
            s.timeline.tracks[above].clips.push(incoming);
            s.selected = Some((above, s.timeline.tracks[above].clips.len() - 1));
        });
    }

    pub fn duplicate(&mut self) {
        if let Some((track, clip)) = self.selected {
            self.edit(|s| {
                let Some(t) = s.timeline.tracks.get_mut(track) else {
                    return;
                };
                if let Some(mut copy) = t.clips.get(clip).copied() {
                    copy.start = t.end();
                    t.clips.push(copy);
                    s.selected = Some((track, t.clips.len() - 1));
                }
            });
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_dissolve_overlaps_two_clips_and_moves_the_rest() {
        let mut timeline = Timeline::default();
        timeline
            .tracks
            .push(Track::new("Video 1", TrackKind::Video));
        for source in 0..3 {
            timeline.append(0, source, 4.0);
        }
        let mut s = Session::new(timeline);
        s.selected = Some((0, 1));
        s.dissolve(1.0);
        assert_eq!(s.timeline.tracks.len(), 2);
        let incoming = s.timeline.tracks[1].clips[0];
        assert_eq!((incoming.start, incoming.fade_in), (3.0, 1.0));
        assert_eq!(s.timeline.tracks[0].clips[1].start, 7.0);
        // The next one goes back under it, so the upper clip fades out.
        s.selected = Some((0, 1));
        s.dissolve(1.0);
        assert_eq!(s.timeline.tracks[0].clips[1].start, 6.0);
        assert_eq!(s.timeline.tracks[1].clips[0].fade_out, 1.0);
        assert_eq!(s.timeline.duration(), 10.0);
        s.undo();
        s.undo();
        assert_eq!(s.timeline.duration(), 12.0);
    }
}
