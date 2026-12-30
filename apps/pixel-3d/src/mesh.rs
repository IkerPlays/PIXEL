//! Polygon meshes, the primitives and the editing operations.

use crate::math::{add, cross, normalize, scale, sub, Vec3};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::f32::consts::{PI, TAU};

/// Largest mesh the operations will grow to.
pub const MAX_FACES: usize = 60_000;

/// Faces are convex polygons, counter clockwise seen from outside.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Mesh {
    pub vertices: Vec<Vec3>,
    pub faces: Vec<Vec<u32>>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Primitive {
    Cube,
    Plane,
    Sphere,
    Cylinder,
    Cone,
    Torus,
    Pyramid,
    Prism,
    Capsule,
}

impl Primitive {
    pub const ALL: [Primitive; 9] = [
        Primitive::Cube,
        Primitive::Plane,
        Primitive::Sphere,
        Primitive::Cylinder,
        Primitive::Cone,
        Primitive::Torus,
        Primitive::Pyramid,
        Primitive::Prism,
        Primitive::Capsule,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Primitive::Cube => "Cube",
            Primitive::Plane => "Plane",
            Primitive::Sphere => "Sphere",
            Primitive::Cylinder => "Cylinder",
            Primitive::Cone => "Cone",
            Primitive::Torus => "Torus",
            Primitive::Pyramid => "Pyramid",
            Primitive::Prism => "Prism",
            Primitive::Capsule => "Capsule",
        }
    }

    pub fn mesh(self) -> Mesh {
        match self {
            Primitive::Cube => cube(),
            Primitive::Plane => Mesh {
                vertices: vec![
                    [-1.0, 0.0, -1.0],
                    [-1.0, 0.0, 1.0],
                    [1.0, 0.0, 1.0],
                    [1.0, 0.0, -1.0],
                ],
                faces: vec![vec![0, 1, 2, 3]],
            },
            // Rows of latitude from the top; the poles collapse into triangles.
            Primitive::Sphere => revolve(
                &(0..=14)
                    .map(|i| {
                        let a = PI * i as f32 / 14.0;
                        (a.sin(), a.cos())
                    })
                    .collect::<Vec<_>>(),
                24,
            ),
            // Rings along the side give bones something to bend.
            Primitive::Cylinder => {
                let mut profile = vec![(0.0, 1.0)];
                profile.extend((0..=8).map(|i| (1.0, 1.0 - i as f32 / 4.0)));
                profile.push((0.0, -1.0));
                revolve(&profile, 24)
            }
            Primitive::Cone => revolve(&[(0.0, 1.0), (1.0, -1.0), (0.0, -1.0)], 24),
            Primitive::Torus => revolve(
                &(0..=12)
                    .map(|i| {
                        let a = TAU * i as f32 / 12.0;
                        (1.0 + 0.35 * a.sin(), 0.35 * a.cos())
                    })
                    .collect::<Vec<_>>(),
                32,
            ),
            Primitive::Pyramid => revolve(&[(0.0, 1.0), (1.4, -1.0), (0.0, -1.0)], 4),
            Primitive::Prism => revolve(&[(0.0, 1.0), (1.0, 1.0), (1.0, -1.0), (0.0, -1.0)], 6),
            // Two half spheres joined by a straight side.
            Primitive::Capsule => revolve(
                &(0..=13)
                    .map(|i| {
                        let top = i <= 6;
                        let a = PI * (if top { i } else { i - 1 }) as f32 / 12.0;
                        (0.7 * a.sin(), 0.7 * a.cos() + if top { 0.5 } else { -0.5 })
                    })
                    .collect::<Vec<_>>(),
                24,
            ),
        }
    }
}

fn cube() -> Mesh {
    Mesh {
        vertices: vec![
            [-1.0, -1.0, -1.0],
            [1.0, -1.0, -1.0],
            [1.0, 1.0, -1.0],
            [-1.0, 1.0, -1.0],
            [-1.0, -1.0, 1.0],
            [1.0, -1.0, 1.0],
            [1.0, 1.0, 1.0],
            [-1.0, 1.0, 1.0],
        ],
        faces: vec![
            vec![4, 5, 6, 7],
            vec![1, 0, 3, 2],
            vec![5, 1, 2, 6],
            vec![0, 4, 7, 3],
            vec![7, 6, 2, 3],
            vec![0, 1, 5, 4],
        ],
    }
}

/// Spins a profile of `(radius, height)` points around the vertical axis.
/// The profile runs from the top down on the outside of the solid.
fn revolve(profile: &[(f32, f32)], segments: u32) -> Mesh {
    let mut mesh = Mesh::default();
    // Where each profile point starts and whether it sits on the axis.
    let mut rings: Vec<(u32, bool)> = Vec::new();
    for &(radius, height) in profile {
        let pole = radius.abs() < 1e-4;
        rings.push((mesh.vertices.len() as u32, pole));
        for s in 0..if pole { 1 } else { segments } {
            let a = TAU * s as f32 / segments as f32;
            mesh.vertices
                .push([radius * a.cos(), height, -radius * a.sin()]);
        }
    }
    for pair in rings.windows(2) {
        let ((top, top_pole), (bottom, bottom_pole)) = (pair[0], pair[1]);
        for s in 0..segments {
            let next = (s + 1) % segments;
            let face = match (top_pole, bottom_pole) {
                (true, false) => vec![top, bottom + s, bottom + next],
                (false, true) => vec![top + s, bottom, top + next],
                (false, false) => vec![top + s, bottom + s, bottom + next, top + next],
                (true, true) => continue,
            };
            mesh.faces.push(face);
        }
    }
    mesh
}

impl Mesh {
    /// Every index points at a finite vertex.
    pub fn valid(&self) -> bool {
        self.faces.len() <= MAX_FACES
            && self.vertices.iter().flatten().all(|v| v.is_finite())
            && self
                .faces
                .iter()
                .all(|f| f.len() >= 3 && f.iter().all(|&i| (i as usize) < self.vertices.len()))
    }

    pub fn centre(&self, face: usize) -> Vec3 {
        let f = &self.faces[face];
        let sum = f
            .iter()
            .fold([0.0; 3], |s, &i| add(s, self.vertices[i as usize]));
        scale(sum, 1.0 / f.len() as f32)
    }

    /// Outward direction of a face (Newell's method).
    pub fn normal(&self, face: usize) -> Vec3 {
        let f = &self.faces[face];
        let mut n = [0.0; 3];
        for (i, &a) in f.iter().enumerate() {
            let p = self.vertices[a as usize];
            let q = self.vertices[f[(i + 1) % f.len()] as usize];
            n = add(n, cross(p, q));
        }
        normalize(n)
    }

    /// Copies the corners of a face, moved by `place`, and joins them to the old ones.
    /// The face itself ends up on the copies.
    fn raise(&mut self, face: usize, place: impl Fn(Vec3) -> Vec3) -> bool {
        if face >= self.faces.len() || self.faces.len() + self.faces[face].len() > MAX_FACES {
            return false;
        }
        let old = self.faces[face].clone();
        let new: Vec<u32> = old
            .iter()
            .map(|&i| {
                self.vertices.push(place(self.vertices[i as usize]));
                self.vertices.len() as u32 - 1
            })
            .collect();
        for i in 0..old.len() {
            let j = (i + 1) % old.len();
            self.faces.push(vec![old[i], old[j], new[j], new[i]]);
        }
        self.faces[face] = new;
        true
    }

    pub fn extrude(&mut self, face: usize, distance: f32) -> bool {
        if face >= self.faces.len() {
            return false;
        }
        let offset = scale(self.normal(face), distance);
        self.raise(face, |p| add(p, offset))
    }

    /// A smaller face inside the face, `amount` of the way to the centre.
    pub fn inset(&mut self, face: usize, amount: f32) -> bool {
        if face >= self.faces.len() {
            return false;
        }
        let centre = self.centre(face);
        self.raise(face, |p| add(p, scale(sub(centre, p), amount)))
    }

    pub fn delete_face(&mut self, face: usize) -> bool {
        if face >= self.faces.len() {
            return false;
        }
        self.faces.remove(face);
        true
    }

    /// Puts `count` copies of the mesh in a row along `axis`, the first one being the
    /// original, each a little apart from the one before.
    pub fn repeat(&mut self, axis: usize, count: usize) -> bool {
        let fits = self
            .faces
            .len()
            .checked_mul(count)
            .is_some_and(|n| n <= MAX_FACES);
        if axis > 2 || count < 2 || self.vertices.is_empty() || !fits {
            return false;
        }
        let (low, high) = self
            .vertices
            .iter()
            .fold((f32::MAX, f32::MIN), |(l, h), v| {
                (l.min(v[axis]), h.max(v[axis]))
            });
        // A flat mesh has no size along its normal: space it by a unit then.
        let size = if high - low > 1e-4 { high - low } else { 1.0 };
        let vertices = self.vertices.clone();
        let faces = self.faces.clone();
        for copy in 1..count {
            let first = self.vertices.len() as u32;
            let shift = size * 1.1 * copy as f32;
            self.vertices.extend(vertices.iter().map(|v| {
                let mut v = *v;
                v[axis] += shift;
                v
            }));
            self.faces
                .extend(faces.iter().map(|f| f.iter().map(|i| i + first).collect()));
        }
        true
    }

    /// Splits every face into quads around its centre.
    pub fn subdivide(&mut self) -> bool {
        let pieces: usize = self.faces.iter().map(Vec::len).sum();
        if pieces > MAX_FACES {
            return false;
        }
        let mut middles: HashMap<(u32, u32), u32> = HashMap::new();
        let mut faces = Vec::with_capacity(pieces);
        for index in 0..self.faces.len() {
            let centre = self.centre(index);
            let face = self.faces[index].clone();
            let mid: Vec<u32> = (0..face.len())
                .map(|i| {
                    let (a, b) = (face[i], face[(i + 1) % face.len()]);
                    *middles.entry((a.min(b), a.max(b))).or_insert_with(|| {
                        let p = add(self.vertices[a as usize], self.vertices[b as usize]);
                        self.vertices.push(scale(p, 0.5));
                        self.vertices.len() as u32 - 1
                    })
                })
                .collect();
            self.vertices.push(centre);
            let c = self.vertices.len() as u32 - 1;
            for i in 0..face.len() {
                let before = mid[(i + face.len() - 1) % face.len()];
                faces.push(vec![face[i], mid[i], c, before]);
            }
        }
        self.faces = faces;
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::math::dot;

    #[test]
    fn primitives_face_outwards() {
        for p in [
            Primitive::Cube,
            Primitive::Sphere,
            Primitive::Cylinder,
            Primitive::Cone,
        ] {
            let mesh = p.mesh();
            assert!(mesh.valid());
            for i in 0..mesh.faces.len() {
                assert!(
                    dot(mesh.normal(i), mesh.centre(i)) > 0.0,
                    "{p:?} face {i} points inwards"
                );
            }
        }
        assert!(Primitive::Torus.mesh().valid() && Primitive::Plane.mesh().normal(0)[1] > 0.9);
    }

    #[test]
    fn editing_faces() {
        let mut mesh = cube();
        assert!(mesh.extrude(0, 1.0));
        assert_eq!((mesh.faces.len(), mesh.vertices.len()), (10, 12));
        assert_eq!(mesh.centre(0), [0.0, 0.0, 2.0]);
        assert!(mesh.inset(0, 0.5) && mesh.delete_face(0) && !mesh.extrude(999, 1.0));
        let mut mesh = cube();
        assert!(mesh.subdivide());
        assert_eq!((mesh.faces.len(), mesh.vertices.len()), (24, 26));
        assert!(mesh.valid());
    }

    #[test]
    fn repeating_keeps_copies_apart() {
        let mut mesh = cube();
        assert!(mesh.repeat(0, 3) && mesh.valid());
        assert_eq!((mesh.faces.len(), mesh.vertices.len()), (18, 24));
        let right = mesh.vertices.iter().map(|v| v[0]).fold(f32::MIN, f32::max);
        assert!((right - 5.4).abs() < 1e-4, "{right}");
        assert!(!mesh.repeat(3, 2) && !mesh.repeat(0, 1) && !mesh.repeat(0, MAX_FACES));
    }
}
