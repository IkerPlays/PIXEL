//! Objects, camera and light.

use crate::math::{add, cross, normalize, rotate, scale, sub, Vec3};
use crate::mesh::{Mesh, Primitive};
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
        }
    }

    pub fn world(&self, p: Vec3) -> Vec3 {
        let p = [
            p[0] * self.scale[0],
            p[1] * self.scale[1],
            p[2] * self.scale[2],
        ];
        add(rotate(p, self.rotation), self.position)
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Scene {
    pub objects: Vec<Object>,
    /// Direction of the sun: around the vertical axis and above the horizon, degrees.
    pub light_turn: f32,
    pub light_height: f32,
    pub background: [u8; 3],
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
        }
    }
}

impl Scene {
    pub fn valid(&self) -> bool {
        self.objects.len() <= 500
            && self.objects.iter().all(|o| {
                o.mesh.valid()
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
