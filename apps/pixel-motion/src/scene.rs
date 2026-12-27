//! The animation: layers whose properties change through keyframes.

use serde::{Deserialize, Serialize};
use std::path::PathBuf;

/// Animatable properties, in the order they are stored.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Property {
    X,
    Y,
    Scale,
    Rotation,
    Opacity,
}

impl Property {
    pub const ALL: [Property; 5] = [
        Property::X,
        Property::Y,
        Property::Scale,
        Property::Rotation,
        Property::Opacity,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Property::X => "Position X",
            Property::Y => "Position Y",
            Property::Scale => "Scale",
            Property::Rotation => "Rotation",
            Property::Opacity => "Opacity",
        }
    }
}

/// How the value approaches a keyframe from the previous one.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum Easing {
    Linear,
    #[default]
    Smooth,
    Out,
    /// Overshoots slightly and settles.
    Back,
    /// Jumps when the keyframe is reached.
    Hold,
}

impl Easing {
    pub const ALL: [Easing; 5] = [
        Easing::Smooth,
        Easing::Linear,
        Easing::Out,
        Easing::Back,
        Easing::Hold,
    ];

    pub fn apply(self, t: f32) -> f32 {
        match self {
            Easing::Linear => t,
            Easing::Smooth => t * t * (3.0 - 2.0 * t),
            Easing::Out => 1.0 - (1.0 - t).powi(3),
            Easing::Back => {
                let u = t - 1.0;
                1.0 + 2.70158 * u * u * u + 1.70158 * u * u
            }
            Easing::Hold => {
                if t < 1.0 {
                    0.0
                } else {
                    1.0
                }
            }
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Key {
    pub time: f32,
    pub value: f32,
    pub easing: Easing,
}

/// A value that is either constant or driven by keyframes.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Channel {
    pub value: f32,
    /// Sorted by time.
    pub keys: Vec<Key>,
}

/// Two keyframes closer than this are the same one.
pub const SAME_TIME: f32 = 0.02;

impl Channel {
    pub fn fixed(value: f32) -> Self {
        Self {
            value,
            keys: Vec::new(),
        }
    }

    pub fn at(&self, time: f32) -> f32 {
        let Some(first) = self.keys.first() else {
            return self.value;
        };
        if time <= first.time {
            return first.value;
        }
        for pair in self.keys.windows(2) {
            let [a, b] = [pair[0], pair[1]];
            if time < b.time {
                let t = (time - a.time) / (b.time - a.time);
                return a.value + (b.value - a.value) * b.easing.apply(t);
            }
        }
        self.keys.last().map_or(self.value, |k| k.value)
    }

    pub fn key_near(&self, time: f32) -> Option<usize> {
        self.keys
            .iter()
            .position(|k| (k.time - time).abs() < SAME_TIME)
    }

    /// Changes the value at `time`: a keyframe if the channel is animated.
    pub fn set(&mut self, time: f32, value: f32) {
        if self.keys.is_empty() {
            self.value = value;
        } else {
            self.add_key(time, value, Easing::default());
        }
    }

    pub fn add_key(&mut self, time: f32, value: f32, easing: Easing) {
        match self.key_near(time) {
            Some(i) => self.keys[i].value = value,
            None => {
                let at = self.keys.partition_point(|k| k.time < time);
                self.keys.insert(
                    at,
                    Key {
                        time,
                        value,
                        easing,
                    },
                );
            }
        }
    }

    /// Adds a keyframe at `time`, or removes the one that is there.
    pub fn toggle_key(&mut self, time: f32) {
        match self.key_near(time) {
            Some(i) => {
                let removed = self.keys.remove(i);
                if self.keys.is_empty() {
                    self.value = removed.value;
                }
            }
            None => self.add_key(time, self.at(time), Easing::default()),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum Kind {
    Rectangle {
        width: f32,
        height: f32,
        radius: f32,
    },
    Ellipse {
        width: f32,
        height: f32,
    },
    Text {
        text: String,
        size: f32,
    },
    Image {
        path: PathBuf,
    },
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Layer {
    pub name: String,
    pub kind: Kind,
    pub color: [u8; 3],
    pub visible: bool,
    /// Position of the centre, scale (1 = original), degrees and 0..=1 opacity.
    pub channels: [Channel; 5],
}

/// Ready made entrance animations.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Preset {
    FadeIn,
    SlideIn,
    Pop,
    Spin,
    FadeOut,
}

impl Preset {
    pub const ALL: [Preset; 5] = [
        Preset::FadeIn,
        Preset::SlideIn,
        Preset::Pop,
        Preset::Spin,
        Preset::FadeOut,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Preset::FadeIn => "Fade in",
            Preset::SlideIn => "Slide in",
            Preset::Pop => "Pop",
            Preset::Spin => "Spin",
            Preset::FadeOut => "Fade out",
        }
    }
}

impl Layer {
    pub fn new(name: impl Into<String>, kind: Kind, color: [u8; 3], x: f32, y: f32) -> Self {
        Self {
            name: name.into(),
            kind,
            color,
            visible: true,
            channels: [x, y, 1.0, 0.0, 1.0].map(Channel::fixed),
        }
    }

    pub fn channel(&self, p: Property) -> &Channel {
        &self.channels[p as usize]
    }

    pub fn channel_mut(&mut self, p: Property) -> &mut Channel {
        &mut self.channels[p as usize]
    }

    pub fn at(&self, p: Property, time: f32) -> f32 {
        self.channel(p).at(time)
    }

    /// Animates the layer for `length` seconds starting at `time`.
    pub fn apply(&mut self, preset: Preset, time: f32, length: f32) {
        let end = time + length;
        let x = self.at(Property::X, end);
        let scale = self.at(Property::Scale, end);
        let turn = self.at(Property::Rotation, end);
        let opacity = self.at(Property::Opacity, time).max(0.01);
        let mut animate = |p: Property, from: f32, to: f32, easing: Easing| {
            let channel = self.channel_mut(p);
            channel.add_key(time, from, Easing::Linear);
            channel.add_key(end, to, easing);
        };
        match preset {
            Preset::FadeIn => animate(Property::Opacity, 0.0, 1.0, Easing::Smooth),
            Preset::FadeOut => animate(Property::Opacity, opacity, 0.0, Easing::Smooth),
            Preset::SlideIn => animate(Property::X, x - 400.0, x, Easing::Out),
            Preset::Pop => animate(Property::Scale, 0.0, scale, Easing::Back),
            Preset::Spin => animate(Property::Rotation, turn - 360.0, turn, Easing::Out),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Scene {
    pub width: u32,
    pub height: u32,
    pub fps: u32,
    /// Seconds.
    pub duration: f32,
    pub background: [u8; 3],
    /// Bottom layer first.
    pub layers: Vec<Layer>,
}

impl Default for Scene {
    fn default() -> Self {
        Self {
            width: 1280,
            height: 720,
            fps: 30,
            duration: 5.0,
            background: [18, 19, 26],
            layers: Vec::new(),
        }
    }
}

impl Scene {
    /// Rejects values a damaged or hostile project file could carry.
    pub fn valid(&self) -> bool {
        (16..=4096).contains(&self.width)
            && (16..=4096).contains(&self.height)
            && (1..=60).contains(&self.fps)
            && (0.1..=600.0).contains(&self.duration)
            && self.layers.len() <= 500
    }

    pub fn frames(&self) -> u32 {
        (self.duration * self.fps as f32).round().max(1.0) as u32
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keyframes_and_presets() {
        let mut c = Channel::fixed(3.0);
        c.set(1.0, 5.0);
        assert_eq!(c.at(9.0), 5.0);
        c.toggle_key(1.0);
        c.set(2.0, 15.0);
        c.add_key(0.0, 0.0, Easing::Linear);
        assert_eq!(c.keys.len(), 3);
        assert_eq!((c.at(0.5), c.at(1.5), c.at(3.0)), (2.5, 10.0, 15.0));
        let kind = Kind::Ellipse {
            width: 10.0,
            height: 10.0,
        };
        let mut layer = Layer::new("a", kind, [0; 3], 100.0, 50.0);
        layer.apply(Preset::SlideIn, 0.0, 1.0);
        assert_eq!(layer.at(Property::X, 0.0), -300.0);
        assert_eq!(layer.at(Property::X, 1.0), 100.0);
        assert!(!Scene {
            fps: 0,
            ..Scene::default()
        }
        .valid());
    }
}
