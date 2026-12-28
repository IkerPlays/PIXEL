//! Non-destructive timeline shared by PIXEL Video and PIXEL Audio.

use crate::audio::{AudioBuffer, Voice};
use crate::MediaKind;
use pixel_core::{Error, Result};
use pixel_project::{AssetRef, Project};
use serde::{Deserialize, Serialize};
use std::path::PathBuf;

pub const MIN_CLIP: f64 = 0.05;

/// An imported file. `duration` is infinite-free: still images get a default length.
#[derive(Debug, Clone)]
pub struct Source {
    pub path: PathBuf,
    pub name: String,
    pub kind: MediaKind,
    pub duration: f64,
    pub audio: Option<AudioBuffer>,
    /// Cached waveform, 100 buckets per second of audio.
    pub peaks: Vec<f32>,
}

impl Source {
    pub const PEAKS_PER_SECOND: f64 = 100.0;

    pub fn new(path: PathBuf, kind: MediaKind, duration: f64, audio: Option<AudioBuffer>) -> Self {
        let peaks = audio.as_ref().map_or_else(Vec::new, |a| {
            a.peaks((a.duration() * Self::PEAKS_PER_SECOND).ceil() as usize)
        });
        let name = path
            .file_name()
            .unwrap_or_default()
            .to_string_lossy()
            .into_owned();
        Self {
            path,
            name,
            kind,
            duration,
            audio,
            peaks,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Clip {
    pub source: usize,
    /// Position on the timeline, seconds.
    pub start: f64,
    /// In and out points inside the source, seconds.
    pub from: f64,
    pub to: f64,
    /// Seconds over which the clip appears and disappears.
    #[serde(default)]
    pub fade_in: f64,
    #[serde(default)]
    pub fade_out: f64,
    #[serde(default = "one")]
    pub volume: f32,
    /// Picture corrections: -0.5..=0.5, and 1 meaning unchanged.
    #[serde(default)]
    pub brightness: f32,
    #[serde(default = "one")]
    pub contrast: f32,
    #[serde(default = "one")]
    pub saturation: f32,
    /// How fast the source plays: 2 is twice as fast, and higher pitched.
    #[serde(default = "normal")]
    pub speed: f64,
}

/// The slowest and fastest a clip can play.
pub const SPEEDS: std::ops::RangeInclusive<f64> = 0.25..=4.0;

fn normal() -> f64 {
    1.0
}

fn one() -> f32 {
    1.0
}

impl Clip {
    /// Whether the picture is corrected at all.
    pub fn graded(&self) -> bool {
        self.brightness != 0.0 || self.contrast != 1.0 || self.saturation != 1.0
    }

    /// Seconds it lasts on the timeline.
    pub fn length(&self) -> f64 {
        (self.to - self.from) / self.speed
    }
    /// The instant of the source heard and seen at timeline `time`.
    pub fn source_time(&self, time: f64) -> f64 {
        self.from + (time - self.start) * self.speed
    }
    pub fn end(&self) -> f64 {
        self.start + self.length()
    }
    pub fn contains(&self, time: f64) -> bool {
        time >= self.start && time < self.end()
    }

    /// How much of the clip shows at `time`: 0 to 1 following its fades.
    pub fn level(&self, time: f64) -> f32 {
        let into = if self.fade_in > 0.0 {
            (time - self.start) / self.fade_in
        } else {
            1.0
        };
        let left = if self.fade_out > 0.0 {
            (self.end() - time) / self.fade_out
        } else {
            1.0
        };
        into.min(left).clamp(0.0, 1.0) as f32
    }

    /// Moves the left edge by `delta` seconds, keeping the right edge in place.
    pub fn trim_start(&mut self, delta: f64) {
        let delta = delta.clamp(
            (-self.from / self.speed).max(-self.start),
            self.length() - MIN_CLIP,
        );
        self.from += delta * self.speed;
        self.start += delta;
    }

    pub fn trim_end(&mut self, delta: f64, source_duration: f64) {
        let shortest = self.from + MIN_CLIP * self.speed;
        self.to = (self.to + delta * self.speed).clamp(shortest, source_duration.max(shortest));
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum TrackKind {
    Video,
    Audio,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Track {
    pub name: String,
    pub kind: TrackKind,
    pub clips: Vec<Clip>,
    pub gain: f32,
    pub mute: bool,
    pub solo: bool,
    /// -1 is left only, 1 right only.
    #[serde(default)]
    pub pan: f32,
}

impl Track {
    pub fn new(name: impl Into<String>, kind: TrackKind) -> Self {
        Self {
            name: name.into(),
            kind,
            clips: Vec::new(),
            gain: 1.0,
            mute: false,
            solo: false,
            pan: 0.0,
        }
    }

    pub fn end(&self) -> f64 {
        self.clips.iter().map(Clip::end).fold(0.0, f64::max)
    }
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Timeline {
    pub tracks: Vec<Track>,
}

impl Timeline {
    pub fn duration(&self) -> f64 {
        self.tracks.iter().map(Track::end).fold(0.0, f64::max)
    }

    /// Appends the whole source at the end of a track and returns the clip index.
    pub fn append(&mut self, track: usize, source: usize, duration: f64) -> Option<usize> {
        let track = self.tracks.get_mut(track)?;
        let start = track.end();
        track.clips.push(Clip {
            source,
            start,
            from: 0.0,
            to: duration.max(MIN_CLIP),
            fade_in: 0.0,
            fade_out: 0.0,
            volume: 1.0,
            brightness: 0.0,
            contrast: 1.0,
            saturation: 1.0,
            speed: 1.0,
        });
        Some(track.clips.len() - 1)
    }

    /// Cuts a clip in two at `time`.
    pub fn split(&mut self, track: usize, clip: usize, time: f64) -> bool {
        let Some(clips) = self.tracks.get_mut(track).map(|t| &mut t.clips) else {
            return false;
        };
        let Some(c) = clips.get(clip).copied() else {
            return false;
        };
        let cut = c.source_time(time);
        if time - c.start < MIN_CLIP || c.end() - time < MIN_CLIP {
            return false;
        }
        clips[clip].to = cut;
        clips[clip].fade_out = 0.0;
        clips.insert(
            clip + 1,
            Clip {
                start: time,
                from: cut,
                fade_in: 0.0,
                ..c
            },
        );
        true
    }

    /// Changes how fast a clip plays and moves the clips after it along.
    pub fn set_speed(&mut self, track: usize, clip: usize, speed: f64) {
        let Some(clips) = self.tracks.get_mut(track).map(|t| &mut t.clips) else {
            return;
        };
        let Some(c) = clips.get_mut(clip) else { return };
        let end = c.end();
        c.speed = speed.clamp(*SPEEDS.start(), *SPEEDS.end());
        let grown = c.end() - end;
        for (i, other) in clips.iter_mut().enumerate() {
            if i != clip && other.start >= end - 1e-6 {
                other.start += grown;
            }
        }
    }

    fn audible(&self) -> impl Iterator<Item = &Track> {
        let solo = self.tracks.iter().any(|t| t.solo);
        self.tracks
            .iter()
            .filter(move |t| !t.mute && (!solo || t.solo))
    }

    /// Everything that produces sound, ready for playback or mixdown.
    pub fn voices(&self, sources: &[Source]) -> Vec<Voice> {
        self.audible()
            .flat_map(|t| {
                t.clips.iter().filter_map(|c| {
                    let buffer = sources.get(c.source)?.audio.clone()?;
                    Some(Voice {
                        buffer,
                        start: c.start,
                        from: c.from,
                        to: c.to,
                        gain: t.gain * c.volume,
                        pan: t.pan,
                        fade_in: c.fade_in,
                        fade_out: c.fade_out,
                        speed: c.speed,
                    })
                })
            })
            .collect()
    }

    /// Every picture on screen at `time`, the bottom one first.
    pub fn layers_at(&self, time: f64) -> Vec<Clip> {
        self.tracks
            .iter()
            .filter(|t| t.kind == TrackKind::Video && !t.mute)
            .filter_map(|t| t.clips.iter().rev().find(|c| c.contains(time)).copied())
            .collect()
    }

    /// The clip shown on screen at `time`: later video tracks cover earlier ones.
    pub fn visible_at(&self, time: f64) -> Option<Clip> {
        self.tracks
            .iter()
            .rev()
            .filter(|t| t.kind == TrackKind::Video && !t.mute)
            .find_map(|t| t.clips.iter().rev().find(|c| c.contains(time)).copied())
    }
}

/// Saves the timeline with references to the media files (media is not copied).
pub fn store(project: &mut Project, timeline: &Timeline, sources: &[Source]) -> Result<()> {
    project.manifest.assets = sources
        .iter()
        .map(|s| AssetRef {
            name: s.name.clone(),
            path: s.path.to_string_lossy().into_owned(),
            kind: s.kind.label().into(),
            external: true,
        })
        .collect();
    let json = serde_json::to_vec_pretty(timeline).map_err(|e| Error::msg(e.to_string()))?;
    project.entries.insert("timeline.json".into(), json);
    Ok(())
}

/// Returns the timeline and the media paths it refers to, in source order.
pub fn restore(project: &Project) -> Result<(Timeline, Vec<PathBuf>)> {
    let bytes = project
        .entries
        .get("timeline.json")
        .ok_or_else(|| Error::msg("the project has no timeline"))?;
    let timeline: Timeline =
        serde_json::from_slice(bytes).map_err(|e| Error::msg(format!("invalid timeline: {e}")))?;
    let paths: Vec<PathBuf> = project
        .manifest
        .assets
        .iter()
        .map(|a| (&a.path).into())
        .collect();
    let valid = timeline.tracks.iter().flat_map(|t| &t.clips).all(|c| {
        c.source < paths.len()
            && c.start >= 0.0
            && c.from >= 0.0
            && c.to > c.from
            && SPEEDS.contains(&c.speed)
    });
    if !valid {
        return Err(Error::msg("the timeline refers to invalid media"));
    }
    Ok((timeline, paths))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn timeline() -> Timeline {
        let mut t = Timeline {
            tracks: vec![
                Track::new("V1", TrackKind::Video),
                Track::new("A1", TrackKind::Audio),
            ],
        };
        t.append(0, 0, 10.0);
        t
    }

    #[test]
    fn speed_changes_length_and_keeps_neighbours_apart() {
        let mut t = timeline();
        t.append(0, 0, 10.0);
        t.set_speed(0, 0, 2.0);
        let [a, b] = [t.tracks[0].clips[0], t.tracks[0].clips[1]];
        assert_eq!((a.length(), b.start, a.source_time(2.0)), (5.0, 5.0, 4.0));
        assert!(t.split(0, 0, 2.0));
        assert_eq!(t.tracks[0].clips[0].to, 4.0);
        assert_eq!(t.tracks[0].clips[1].from, 4.0);
    }

    #[test]
    fn append_split_trim() {
        let mut t = timeline();
        assert!(t.split(0, 0, 4.0));
        assert!(!t.split(0, 0, 4.0));
        let [a, b] = [t.tracks[0].clips[0], t.tracks[0].clips[1]];
        assert_eq!(
            (a.from, a.to, b.start, b.from, b.to),
            (0.0, 4.0, 4.0, 4.0, 10.0)
        );
        let mut c = b;
        c.trim_start(100.0);
        assert!((c.length() - MIN_CLIP).abs() < 1e-9 && (c.end() - 10.0).abs() < 1e-9);
        c.trim_start(-100.0);
        assert_eq!((c.start, c.from), (0.0, 0.0));
        c.trim_end(100.0, 10.0);
        assert_eq!(c.to, 10.0);
        assert_eq!(t.visible_at(5.0), Some(b));
        assert_eq!(t.visible_at(11.0), None);
        assert_eq!(t.duration(), 10.0);
    }

    #[test]
    fn project_round_trip_and_mute() {
        let audio = AudioBuffer::new(10, vec![0.5; 200]);
        let sources = vec![Source::new(
            "x.wav".into(),
            MediaKind::Audio,
            10.0,
            Some(audio),
        )];
        let mut t = timeline();
        assert_eq!(t.voices(&sources).len(), 1);
        t.tracks[0].mute = true;
        assert!(t.voices(&sources).is_empty());
        let mut p = Project::new("pixel-audio", "t");
        store(&mut p, &t, &sources).unwrap();
        let (back, paths) = restore(&Project::from_bytes(&p.to_bytes().unwrap()).unwrap()).unwrap();
        assert_eq!(back, t);
        assert_eq!(paths, [PathBuf::from("x.wav")]);
    }
}
