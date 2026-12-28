//! Objects, camera and light.

use crate::math::{add, cross, normalize, rotate, scale, sub, Vec3};
use crate::mesh::{Mesh, Primitive};
use crate::rig::{Bone, Key, Pose, MAX_BONES};
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Object {
    pub name: String,
    pub mesh: Mesh,
    pub position: Vec3,
    /// Degrees around each axis.
    pub rotation: Vec3,
    pub scale: Vec3,
    pub color: [u8; 3],
    pub visible: bool,
    /// Blends the light across the edges, for round things.
    pub smooth: bool,
    #[serde(default)]
    pub bones: Vec<Bone>,
    /// Bone rotations while the object is not animated.
    #[serde(default)]
    pub bend: Vec<Vec3>,
    #[serde(default)]
    pub keys: Vec<Key>,
}

impl Object {
    pub fn new(name: impl Into<String>, mesh: Mesh) -> Self {
        Self {
            name: name.into(),
            mesh,
            position: [0.0; 3],
            rotation: [0.0; 3],
            scale: [1.0; 3],
            color: [190, 195, 210],
            visible: true,
            smooth: false,
            bones: Vec::new(),
            bend: Vec::new(),
            keys: Vec::new(),
        }
    }

    pub fn world(&self, p: Vec3) -> Vec3 {
        let pose = self.pose_at(0.0);
        let scaled = [
            p[0] * pose.scale[0],
            p[1] * pose.scale[1],
            p[2] * pose.scale[2],
        ];
        place(scaled, &pose)
    }

    /// The vertices in the world at `time`, bones applied.
    pub fn vertices_at(&self, time: f32) -> Vec<Vec3> {
        let pose = self.pose_at(time);
        self.skinned(&pose)
            .into_iter()
            .map(|p| place(p, &pose))
            .collect()
    }
}

impl Object {
    /// The same object reflected across the world's YZ plane, pose and animation
    /// included.
    pub fn mirrored(&self) -> Object {
        let point = |p: &mut Vec3| p[0] = -p[0];
        let turn = |r: &mut Vec3| (r[1], r[2]) = (-r[1], -r[2]);
        let mut out = self.clone();
        out.name.push_str(" mirrored");
        point(&mut out.position);
        turn(&mut out.rotation);
        out.mesh.vertices.iter_mut().for_each(point);
        // A reflection turns faces inside out.
        out.mesh.faces.iter_mut().for_each(|f| f.reverse());
        for bone in &mut out.bones {
            point(&mut bone.head);
            point(&mut bone.tail);
        }
        out.bend.iter_mut().for_each(turn);
        for key in &mut out.keys {
            point(&mut key.pose.position);
            turn(&mut key.pose.rotation);
            key.pose.bones.iter_mut().for_each(turn);
        }
        out
    }
}

/// Turns and moves an already scaled point of an object into the world.
pub fn place(p: Vec3, pose: &Pose) -> Vec3 {
    add(rotate(p, pose.rotation), pose.position)
}

fn default_duration() -> f32 {
    4.0
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Scene {
    pub objects: Vec<Object>,
    /// Direction of the sun: around the vertical axis and above the horizon, degrees.
    pub light_turn: f32,
    pub light_height: f32,
    pub background: [u8; 3],
    /// Length of the animation in seconds.
    #[serde(default = "default_duration")]
    pub duration: f32,
}

impl Default for Scene {
    fn default() -> Self {
        let mut cube = Object::new("Cube 1", Primitive::Cube.mesh());
        cube.position = [0.0, 1.0, 0.0];
        Self {
            objects: vec![cube],
            light_turn: 35.0,
            light_height: 55.0,
            background: [28, 30, 40],
            duration: default_duration(),
        }
    }
}

impl Scene {
    pub fn valid(&self) -> bool {
        (0.1..=600.0).contains(&self.duration)
            && self.objects.len() <= 500
            && self.objects.iter().all(|o| {
                o.mesh.valid()
                    && o.bones.len() <= MAX_BONES
                    && o.keys.len() <= 1000
                    && o.keys.iter().all(|k| k.time.is_finite())
                    && o.position
                        .iter()
                        .chain(&o.rotation)
                        .chain(&o.scale)
                        .all(|v| v.is_finite())
            })
    }

    /// Unit vector pointing towards the light.
    pub fn light(&self) -> Vec3 {
        let (st, ct) = self.light_turn.to_radians().sin_cos();
        let (sh, ch) = self.light_height.to_radians().sin_cos();
        [ch * st, sh, ch * ct]
    }
}

/// Orbits around a target.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Camera {
    pub yaw: f32,
    pub pitch: f32,
    pub distance: f32,
    pub target: Vec3,
}

impl Default for Camera {
    fn default() -> Self {
        Self {
            yaw: 35.0,
            pitch: 25.0,
            distance: 9.0,
            target: [0.0, 1.0, 0.0],
        }
    }
}

/// Half the vertical field of view, as its tangent.
const LENS: f32 = 0.42;
pub const NEAR: f32 = 0.05;

impl Camera {
    pub fn position(&self) -> Vec3 {
        let (sy, cy) = self.yaw.to_radians().sin_cos();
        let (sp, cp) = self.pitch.to_radians().sin_cos();
        add(self.target, scale([cp * sy, sp, cp * cy], self.distance))
    }

    /// Right, up and forward of the view.
    pub fn axes(&self) -> [Vec3; 3] {
        let forward = normalize(sub(self.target, self.position()));
        let right = normalize(cross(forward, [0.0, 1.0, 0.0]));
        [right, cross(right, forward), forward]
    }

    /// Pixels per world unit at distance one.
    pub fn focal(height: f32) -> f32 {
        height / (2.0 * LENS)
    }

    /// World units covered by one pixel at the target's distance.
    pub fn pixel(&self, height: f32) -> f32 {
        self.distance / Self::focal(height)
    }
}
