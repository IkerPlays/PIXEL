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

    /// Plays the keyframes backwards within `0..=duration`.
    pub fn reverse(&mut self, duration: f32) {
        // An easing shapes the way into its key, so it moves to the neighbour.
        let easings: Vec<Easing> = self.keys.iter().map(|k| k.easing).collect();
        for (i, key) in self.keys.iter_mut().enumerate() {
            key.time = (duration - key.time).max(0.0);
            key.easing = easings.get(i + 1).copied().unwrap_or_default();
        }
        self.keys.reverse();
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
    /// A regular polygon, or a star when `inner` is below one.
    Polygon {
        size: f32,
        sides: u32,
        inner: f32,
    },
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Layer {
    pub name: String,
    pub kind: Kind,
    pub color: [u8; 3],
    pub visible: bool,
    /// Position of the pivot, scale (1 = original), degrees and 0..=1 opacity.
    pub channels: [Channel; 5],
    /// Identifies the layer for others that follow it.
    #[serde(default)]
    pub id: u64,
    /// The layer this one is attached to: it moves, turns and grows with it.
    #[serde(default)]
    pub parent: Option<u64>,
    /// Point it turns and scales around, in layer pixels from the centre.
    #[serde(default)]
    pub pivot: [f32; 2],
}

/// Where a layer ends up: its pivot, size and angle in scene coordinates.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Placement {
    pub x: f32,
    pub y: f32,
    pub scale: f32,
    pub degrees: f32,
}

impl Placement {
    const ORIGIN: Placement = Placement {
        x: 0.0,
        y: 0.0,
        scale: 1.0,
        degrees: 0.0,
    };

    /// A vector of this layer's own space, turned and scaled into the parent's.
    pub fn apply(self, x: f32, y: f32) -> (f32, f32) {
        let (sin, cos) = self.degrees.to_radians().sin_cos();
        (
            (x * cos - y * sin) * self.scale,
            (x * sin + y * cos) * self.scale,
        )
    }

    /// The opposite of [`apply`](Self::apply).
    pub fn undo(self, x: f32, y: f32) -> (f32, f32) {
        let (sin, cos) = self.degrees.to_radians().sin_cos();
        let scale = if self.scale.abs() < 1e-4 {
            1e-4
        } else {
            self.scale
        };
        ((x * cos + y * sin) / scale, (-x * sin + y * cos) / scale)
    }

    fn inside(self, parent: Placement) -> Placement {
        let (x, y) = parent.apply(self.x, self.y);
        Placement {
            x: parent.x + x,
            y: parent.y + y,
            scale: self.scale * parent.scale,
            degrees: self.degrees + parent.degrees,
        }
    }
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
            id: 0,
            parent: None,
            pivot: [0.0; 2],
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

    /// The layer's own transform, relative to its parent.
    pub fn local(&self, time: f32) -> Placement {
        Placement {
            x: self.at(Property::X, time),
            y: self.at(Property::Y, time),
            scale: self.at(Property::Scale, time),
            degrees: self.at(Property::Rotation, time),
        }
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
    /// Music or another sound for the MP4, from its start.
    #[serde(default)]
    pub sound: Option<std::path::PathBuf>,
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
            sound: None,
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

    pub fn index_of(&self, id: u64) -> Option<usize> {
        self.layers.iter().position(|l| l.id == id)
    }

    /// Gives every layer its own identity (files from before had none).
    pub fn number(&mut self) {
        let mut next = self.layers.iter().map(|l| l.id).max().unwrap_or(0);
        let mut seen = std::collections::HashSet::new();
        for layer in &mut self.layers {
            if layer.id == 0 || !seen.insert(layer.id) {
                next += 1;
                layer.id = next;
                seen.insert(next);
            }
        }
    }

    /// Where the parents of a layer put its space. Loops are cut off.
    pub fn parent_placement(&self, index: usize, time: f32) -> Placement {
        let mut chain = Vec::new();
        let mut current = self.layers.get(index).and_then(|l| l.parent);
        while let Some(i) = current.and_then(|id| self.index_of(id)) {
            if i == index || chain.contains(&i) {
                break;
            }
            chain.push(i);
            current = self.layers[i].parent;
        }
        chain.iter().rev().fold(Placement::ORIGIN, |outer, &i| {
            self.layers[i].local(time).inside(outer)
        })
    }

    pub fn placement(&self, index: usize, time: f32) -> Placement {
        self.layers[index]
            .local(time)
            .inside(self.parent_placement(index, time))
    }

    /// Where the middle of the layer is, which the pivot may be away from.
    pub fn centre(&self, index: usize, time: f32) -> (f32, f32) {
        let at = self.placement(index, time);
        let [px, py] = self.layers[index].pivot;
        let (x, y) = at.apply(px, py);
        (at.x - x, at.y - y)
    }

    /// True if `ancestor` is `index` or one of its parents.
    pub fn follows(&self, index: usize, ancestor: usize) -> bool {
        let mut current = Some(index);
        for _ in 0..self.layers.len() {
            match current {
                Some(i) if i == ancestor => return true,
                Some(i) => current = self.layers[i].parent.and_then(|id| self.index_of(id)),
                None => break,
            }
        }
        false
    }

    /// Attaches a layer to another, or frees it, without moving it on screen.
    pub fn set_parent(&mut self, index: usize, parent: Option<usize>, time: f32) -> bool {
        if index >= self.layers.len()
            || parent.is_some_and(|p| p >= self.layers.len() || self.follows(p, index))
        {
            return false;
        }
        let old = self.parent_placement(index, time);
        let new = parent.map_or(Placement::ORIGIN, |p| self.placement(p, time));
        let layer = &mut self.layers[index];
        // Every instant with a position keyframe is converted.
        let mut times: Vec<f32> = [Property::X, Property::Y]
            .iter()
            .flat_map(|&p| layer.channel(p).keys.iter().map(|k| k.time))
            .collect();
        times.sort_by(f32::total_cmp);
        times.dedup_by(|a, b| (*a - *b).abs() < SAME_TIME);
        let convert = |x: f32, y: f32| {
            let (wx, wy) = old.apply(x, y);
            new.undo(old.x + wx - new.x, old.y + wy - new.y)
        };
        let moved: Vec<(f32, (f32, f32))> = times
            .iter()
            .map(|&t| {
                (
                    t,
                    convert(layer.at(Property::X, t), layer.at(Property::Y, t)),
                )
            })
            .collect();
        let fixed = convert(
            layer.channel(Property::X).value,
            layer.channel(Property::Y).value,
        );
        for (axis, value) in [(Property::X, fixed.0), (Property::Y, fixed.1)] {
            let channel = layer.channel_mut(axis);
            channel.value = value;
            if !channel.keys.is_empty() {
                for &(t, (x, y)) in &moved {
                    let value = if axis == Property::X { x } else { y };
                    channel.add_key(t, value, Easing::default());
                }
            }
        }
        let turn = old.degrees - new.degrees;
        let grow = old.scale / new.scale.abs().max(1e-4);
        let rotation = layer.channel_mut(Property::Rotation);
        rotation.value += turn;
        rotation.keys.iter_mut().for_each(|k| k.value += turn);
        let scale = layer.channel_mut(Property::Scale);
        scale.value *= grow;
        scale.keys.iter_mut().for_each(|k| k.value *= grow);
        let parent = parent.map(|p| self.layers[p].id);
        self.layers[index].parent = parent;
        true
    }

    /// Moves the pivot without moving what is seen.
    pub fn set_pivot(&mut self, index: usize, pivot: [f32; 2], time: f32) {
        let local = self.layers[index].local(time);
        let layer = &mut self.layers[index];
        let (dx, dy) = local.apply(pivot[0] - layer.pivot[0], pivot[1] - layer.pivot[1]);
        layer.pivot = pivot;
        for (axis, delta) in [(Property::X, dx), (Property::Y, dy)] {
            let channel = layer.channel_mut(axis);
            channel.value += delta;
            channel.keys.iter_mut().for_each(|k| k.value += delta);
        }
    }

    pub fn frames(&self) -> u32 {
        (self.duration * self.fps as f32).round().max(1.0) as u32
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_reversed_channel_ends_where_it_started() {
        let mut c = Channel::fixed(0.0);
        c.add_key(0.0, 10.0, Easing::Linear);
        c.add_key(1.0, 30.0, Easing::Linear);
        c.reverse(4.0);
        assert_eq!((c.at(3.0), c.at(3.5), c.at(4.0)), (30.0, 20.0, 10.0));
    }

    #[test]
    fn children_follow_and_pivots_hold_still() {
        let shape = Kind::Ellipse {
            width: 20.0,
            height: 20.0,
        };
        let mut scene = Scene {
            layers: vec![
                Layer::new("arm", shape.clone(), [0; 3], 100.0, 100.0),
                Layer::new("hand", shape, [0; 3], 150.0, 100.0),
            ],
            ..Scene::default()
        };
        scene.number();
        assert!(scene.set_parent(1, Some(0), 0.0));
        assert!(!scene.set_parent(0, Some(1), 0.0), "no loops");
        assert_eq!(scene.centre(1, 0.0), (150.0, 100.0));
        scene.layers[0].channel_mut(Property::Rotation).value = 90.0;
        let (x, y) = scene.centre(1, 0.0);
        assert!((x - 100.0).abs() < 1e-3 && (y - 150.0).abs() < 1e-3);
        assert!(scene.set_parent(1, None, 0.0));
        assert!((scene.centre(1, 0.0).1 - 150.0).abs() < 1e-3);
        scene.set_pivot(0, [-10.0, 0.0], 0.0);
        let (x, y) = scene.centre(0, 0.0);
        assert!((x - 100.0).abs() < 1e-3 && (y - 100.0).abs() < 1e-3);
    }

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
