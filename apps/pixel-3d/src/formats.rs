//! OBJ import and export, and STL export for 3D printing.

use crate::math::{add, cross, normalize, sub, Vec3};
use crate::mesh::{Mesh, MAX_FACES};
use crate::scene::{Object, Scene};
use pixel_core::{Error, Result};
use std::collections::HashMap;
use std::fmt::Write;

pub fn to_obj(scene: &Scene) -> String {
    let mut out = String::from("# Exported by PIXEL 3D\n");
    let mut first = 1;
    for object in scene.objects.iter().filter(|o| o.visible) {
        let _ = writeln!(out, "o {}", object.name.replace(char::is_whitespace, "_"));
        for &p in &object.mesh.vertices {
            let [x, y, z] = object.world(p);
            let _ = writeln!(out, "v {x} {y} {z}");
        }
        for face in &object.mesh.faces {
            out.push('f');
            for &i in face {
                let _ = write!(out, " {}", first + i as usize);
            }
            out.push('\n');
        }
        first += object.mesh.vertices.len();
    }
    out
}

/// Reads the vertices and faces of an OBJ file, one object per `o` or `g` group.
pub fn from_obj(text: &str) -> Result<Vec<Object>> {
    let mut vertices: Vec<Vec3> = Vec::new();
    let mut groups: Vec<(String, Vec<Vec<usize>>)> = vec![("Model".into(), Vec::new())];
    let mut faces = 0;
    for line in text.lines() {
        let mut words = line.split_whitespace();
        match words.next() {
            Some("v") => {
                let mut p = [0.0f32; 3];
                for value in &mut p {
                    *value = words
                        .next()
                        .and_then(|w| w.parse().ok())
                        .filter(|v: &f32| v.is_finite())
                        .ok_or_else(|| Error::msg("invalid vertex in the OBJ file"))?;
                }
                vertices.push(p);
            }
            Some("f") => {
                let face = words
                    .map(|w| {
                        // `3`, `3/1`, `3//2`; negative numbers count from the end.
                        let n: i64 = w.split('/').next()?.parse().ok()?;
                        let i = if n < 0 {
                            vertices.len() as i64 + n
                        } else {
                            n - 1
                        };
                        usize::try_from(i).ok().filter(|&i| i < vertices.len())
                    })
                    .collect::<Option<Vec<_>>>()
                    .filter(|f| f.len() >= 3)
                    .ok_or_else(|| Error::msg("invalid face in the OBJ file"))?;
                faces += 1;
                if faces > MAX_FACES {
                    return Err(Error::msg("the model has too many faces"));
                }
                if let Some(group) = groups.last_mut() {
                    group.1.push(face);
                }
            }
            Some("o" | "g") => {
                let name = words.collect::<Vec<_>>().join(" ");
                groups.push((name, Vec::new()));
            }
            _ => {}
        }
    }
    let objects: Vec<Object> = groups
        .into_iter()
        .filter(|g| !g.1.is_empty())
        .map(|(name, faces)| {
            // Each object keeps only the vertices it uses.
            let mut mesh = Mesh::default();
            let mut seen = HashMap::new();
            for face in faces {
                let face = face
                    .into_iter()
                    .map(|i| {
                        *seen.entry(i).or_insert_with(|| {
                            mesh.vertices.push(vertices[i]);
                            mesh.vertices.len() as u32 - 1
                        })
                    })
                    .collect();
                mesh.faces.push(face);
            }
            let name = if name.is_empty() {
                "Model".into()
            } else {
                name
            };
            Object::new(name, mesh)
        })
        .collect();
    if objects.is_empty() {
        return Err(Error::msg("the OBJ file has no faces"));
    }
    Ok(objects)
}

/// Binary STL with Z up, as printing programs expect.
pub fn to_stl(scene: &Scene) -> Vec<u8> {
    let mut triangles = Vec::new();
    for object in scene.objects.iter().filter(|o| o.visible) {
        for face in &object.mesh.faces {
            let points: Vec<Vec3> = face
                .iter()
                .map(|&i| {
                    let [x, y, z] = object.world(object.mesh.vertices[i as usize]);
                    [x, -z, y]
                })
                .collect();
            for k in 1..points.len() - 1 {
                triangles.push([points[0], points[k], points[k + 1]]);
            }
        }
    }
    let mut out = vec![0u8; 80];
    out.extend((triangles.len() as u32).to_le_bytes());
    for [a, b, c] in triangles {
        let normal = normalize(cross(sub(b, a), sub(c, a)));
        for v in [add(normal, [0.0; 3]), a, b, c] {
            for n in v {
                out.extend(n.to_le_bytes());
            }
        }
        out.extend([0, 0]);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn obj_round_trip_and_stl() {
        let scene = Scene::default();
        let back = from_obj(&to_obj(&scene)).unwrap();
        assert_eq!(back.len(), 1);
        // Vertices are renumbered, but every face keeps its corners.
        let corners = |o: &Object, world: bool| -> Vec<Vec<Vec3>> {
            let at = |&i: &u32| {
                let p = o.mesh.vertices[i as usize];
                if world {
                    o.world(p)
                } else {
                    p
                }
            };
            o.mesh
                .faces
                .iter()
                .map(|f| f.iter().map(at).collect())
                .collect()
        };
        assert_eq!(corners(&back[0], false), corners(&scene.objects[0], true));
        assert_eq!(to_stl(&scene).len(), 84 + 12 * 50);
        let relative = from_obj("v 0 0 0\nv 1 0 0\nv 0 1 0\nf -3/1 -2//1 -1\n").unwrap();
        assert_eq!(relative[0].mesh.faces[0], [0, 1, 2]);
        for bad in ["", "v 1 2\n", "v 0 0 0\nf 1 2 3\n", "v nan 0 0\n"] {
            assert!(from_obj(bad).is_err(), "{bad:?}");
        }
    }
}
