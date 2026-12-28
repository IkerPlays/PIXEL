//! Bones, automatic skin weights and keyframed poses.

use crate::math::{add, dot, rotate, scale, sub, Vec3};
use crate::scene::Object;
use serde::{Deserialize, Serialize};

pub const MAX_BONES: usize = 64;

/// A bone in the object's rest shape. Its pose is a rotation around the head.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Bone {
    pub name: String,
    /// Always an earlier bone, so chains cannot loop.
    pub parent: Option<usize>,
    pub head: Vec3,
    pub tail: Vec3,
}

/// Everything that can change over time.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Pose {
    pub position: Vec3,
    pub rotation: Vec3,
    pub scale: Vec3,
    /// Degrees, one per bone.
    #[serde(default)]
    pub bones: Vec<Vec3>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Key {
    pub time: f32,
    pub pose: Pose,
    /// Constant speed instead of easing in and out.
    #[serde(default)]
    pub linear: bool,
}

pub const SAME_TIME: f32 = 0.02;

fn mix(a: Vec3, b: Vec3, t: f32) -> Vec3 {
    add(a, scale(sub(b, a), t))
}

impl Object {
    fn rest_pose(&self) -> Pose {
        Pose {
            position: self.position,
            rotation: self.rotation,
            scale: self.scale,
            bones: self.bend.clone(),
        }
    }

    pub fn key_near(&self, time: f32) -> Option<usize> {
        self.keys
            .iter()
            .position(|k| (k.time - time).abs() < SAME_TIME)
    }

    pub fn pose_at(&self, time: f32) -> Pose {
        let mut pose = match self.keys.iter().position(|k| k.time > time) {
            _ if self.keys.is_empty() => self.rest_pose(),
            Some(0) => self.keys[0].pose.clone(),
            None => self.keys[self.keys.len() - 1].pose.clone(),
            Some(next) => {
                let (a, b) = (&self.keys[next - 1], &self.keys[next]);
                let mut t = (time - a.time) / (b.time - a.time);
                if !b.linear {
                    t = t * t * (3.0 - 2.0 * t);
                }
                Pose {
                    position: mix(a.pose.position, b.pose.position, t),
                    rotation: mix(a.pose.rotation, b.pose.rotation, t),
                    scale: mix(a.pose.scale, b.pose.scale, t),
                    bones: (0..self.bones.len())
                        .map(|i| {
                            let at = |p: &Pose| p.bones.get(i).copied().unwrap_or_default();
                            mix(at(&a.pose), at(&b.pose), t)
                        })
                        .collect(),
                }
            }
        };
        pose.bones.resize(self.bones.len(), [0.0; 3]);
        pose
    }

    /// Stores a pose: in the keyframe at `time` once the object is animated.
    pub fn set_pose(&mut self, time: f32, pose: Pose) {
        if self.keys.is_empty() {
            self.position = pose.position;
            self.rotation = pose.rotation;
            self.scale = pose.scale;
            self.bend = pose.bones;
        } else {
            self.put_key(time, pose);
        }
    }

    pub fn put_key(&mut self, time: f32, pose: Pose) {
        match self.key_near(time) {
            Some(i) => self.keys[i].pose = pose,
            None => {
                let at = self.keys.partition_point(|k| k.time < time);
                self.keys.insert(
                    at,
                    Key {
                        time,
                        pose,
                        linear: false,
                    },
                );
            }
        }
    }

    /// Adds a keyframe of the current pose, or removes the one at `time`.
    pub fn toggle_key(&mut self, time: f32) {
        match self.key_near(time) {
            Some(i) => {
                let gone = self.keys.remove(i);
                if self.keys.is_empty() {
                    self.set_pose(time, gone.pose);
                }
            }
            None => {
                let pose = self.pose_at(time);
                self.put_key(time, pose);
            }
        }
    }

    /// One full turn around the vertical axis over `duration` seconds.
    pub fn turntable(&mut self, duration: f32) {
        let start = self.pose_at(0.0);
        let mut end = start.clone();
        end.rotation[1] += 360.0;
        self.keys.clear();
        self.put_key(0.0, start);
        self.put_key(duration, end);
        for key in &mut self.keys {
            key.linear = true;
        }
    }

    /// Adds a bone: a child of `parent` continuing it, or a root through the mesh.
    pub fn add_bone(&mut self, parent: Option<usize>) -> Option<usize> {
        if self.bones.len() >= MAX_BONES {
            return None;
        }
        let (head, tail) = match parent.and_then(|p| self.bones.get(p)) {
            Some(p) => (p.tail, add(p.tail, sub(p.tail, p.head))),
            None => {
                let (low, high) = self.bounds();
                let middle = scale(add(low, high), 0.5);
                ([middle[0], low[1], middle[2]], middle)
            }
        };
        let index = self.bones.len();
        self.bones.push(Bone {
            name: format!("Bone {}", index + 1),
            parent: parent.filter(|&p| p < index),
            head,
            tail,
        });
        Some(index)
    }

    /// Replaces the bones with a chain along the longest side of the mesh.
    pub fn add_spine(&mut self, count: usize) {
        let (low, high) = self.bounds();
        let size = sub(high, low);
        let axis = if size[1] >= size[0] && size[1] >= size[2] {
            1
        } else if size[0] >= size[2] {
            0
        } else {
            2
        };
        let count = count.clamp(1, MAX_BONES);
        let point = |i: usize| {
            let mut p = scale(add(low, high), 0.5);
            p[axis] = low[axis] + size[axis] * i as f32 / count as f32;
            p
        };
        self.bones = (0..count)
            .map(|i| Bone {
                name: format!("Bone {}", i + 1),
                parent: i.checked_sub(1),
                head: point(i),
                tail: point(i + 1),
            })
            .collect();
        self.clear_poses();
    }

    pub fn remove_bones(&mut self) {
        self.bones.clear();
        self.clear_poses();
    }

    fn clear_poses(&mut self) {
        self.bend.clear();
        for key in &mut self.keys {
            key.pose.bones.clear();
        }
    }

    fn bounds(&self) -> (Vec3, Vec3) {
        let mut low = [f32::MAX; 3];
        let mut high = [f32::MIN; 3];
        for v in &self.mesh.vertices {
            for i in 0..3 {
                low[i] = low[i].min(v[i]);
                high[i] = high[i].max(v[i]);
            }
        }
        if self.mesh.vertices.is_empty() {
            ([0.0; 3], [0.0; 3])
        } else {
            (low, high)
        }
    }

    /// Where a point of the rest shape goes when it follows `bone` in `pose`.
    /// The result already has the object's scale, so that stretched objects bend
    /// without shearing.
    pub fn follow(&self, bone: usize, pose: &Pose, p: Vec3) -> Vec3 {
        let mut p = stretch(p, pose.scale);
        let mut current = Some(bone);
        while let Some(i) = current {
            let Some(b) = self.bones.get(i) else { break };
            let turn = pose.bones.get(i).copied().unwrap_or_default();
            let head = stretch(b.head, pose.scale);
            p = add(rotate(sub(p, head), turn), head);
            current = b.parent.filter(|&parent| parent < i);
        }
        p
    }

    /// The scaled mesh bent by its bones. A vertex follows the nearest one,
    /// blending with the second only near the joint between them.
    pub fn skinned(&self, pose: &Pose) -> Vec<Vec3> {
        let scaled = |v| stretch(v, pose.scale);
        if self.bones.is_empty() || pose.bones.iter().all(|r| *r == [0.0; 3]) {
            return self.mesh.vertices.iter().map(|&v| scaled(v)).collect();
        }
        self.mesh
            .vertices
            .iter()
            .map(|&v| {
                let mut best = [(f32::MAX, 0), (f32::MAX, 0)];
                for (i, bone) in self.bones.iter().enumerate() {
                    let d = distance(scaled(v), scaled(bone.head), scaled(bone.tail));
                    if d < best[0].0 {
                        best = [(d, i), best[0]];
                    } else if d < best[1].0 {
                        best[1] = (d, i);
                    }
                }
                let first = self.follow(best[0].1, pose, v);
                if best[1].0 == f32::MAX {
                    return first;
                }
                // Squared distances differ by how far along the chain the vertex
                // is from the joint, whatever the thickness of the mesh.
                let bone = &self.bones[best[0].1];
                let along = sub(scaled(bone.tail), scaled(bone.head));
                let reach = (dot(along, along) * 0.5).max(1e-6);
                let gap = best[1].0 * best[1].0 - best[0].0 * best[0].0;
                let blend = 0.5 * (1.0 - gap / reach).clamp(0.0, 1.0);
                mix(first, self.follow(best[1].1, pose, v), blend)
            })
            .collect()
    }
}

fn stretch(p: Vec3, by: Vec3) -> Vec3 {
    [p[0] * by[0], p[1] * by[1], p[2] * by[2]]
}

/// Distance from a point to a segment.
fn distance(p: Vec3, a: Vec3, b: Vec3) -> f32 {
    let along = sub(b, a);
    let length = dot(along, along);
    let t = if length > 1e-9 {
        (dot(sub(p, a), along) / length).clamp(0.0, 1.0)
    } else {
        0.0
    };
    let d = sub(p, add(a, scale(along, t)));
    dot(d, d).sqrt()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::mesh::Primitive;

    #[test]
    fn bones_bend_their_own_end() {
        let mut o = Object::new("c", Primitive::Cylinder.mesh());
        o.add_spine(2);
        assert_eq!((o.bones[0].head[1], o.bones[1].tail[1]), (-1.0, 1.0));
        let mut pose = o.pose_at(0.0);
        pose.bones[1] = [0.0, 0.0, 90.0];
        let bent = o.skinned(&pose);
        for (before, after) in o.mesh.vertices.iter().zip(&bent) {
            let moved = distance(*after, *before, *before);
            if before[1] > 0.9 {
                assert!(moved > 0.5, "the top must bend");
            } else {
                assert!(moved < 0.2 || before[1] > -0.7, "the bottom must stay");
            }
        }
    }

    #[test]
    fn keyframes_interpolate_and_turntable() {
        let mut o = Object::new("c", Primitive::Cube.mesh());
        o.toggle_key(0.0);
        let mut pose = o.pose_at(2.0);
        pose.position[0] = 4.0;
        o.set_pose(2.0, pose);
        assert_eq!(o.keys.len(), 2);
        assert_eq!(o.pose_at(1.0).position[0], 2.0);
        assert_eq!(o.pose_at(9.0).position[0], 4.0);
        o.turntable(4.0);
        assert_eq!(o.pose_at(1.0).rotation[1], 90.0);
        o.toggle_key(4.0);
        o.toggle_key(0.0);
        assert!(o.keys.is_empty());
    }
}
