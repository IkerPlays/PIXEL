//! An editing session on a timeline: selection, undo history and playback.
//! PIXEL Audio and PIXEL Video are built on it.

use crate::playback::Transport;
use crate::timeline::{Source, Timeline};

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
