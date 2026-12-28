//! Software rasterizer with a depth buffer. It also records what each pixel shows,
//! which is how clicking selects.

use crate::math::{add, dot, normalize, scale, sub, Vec3};
use crate::scene::{Camera, Scene, NEAR};
use pixel_renderer::Raster;

#[derive(Debug, Clone, Copy, Default)]
pub struct Options {
    /// Grid and axes, for the editor.
    pub grid: bool,
    pub selected: Option<usize>,
    /// Selected face of the selected object.
    pub face: Option<usize>,
    /// Draw the edges of the selected object.
    pub edges: bool,
    /// Moment of the animation.
    pub time: f32,
    /// Draw the bones of the selected object, one of them highlighted.
    pub bones: bool,
    pub bone: Option<usize>,
}

/// Object and face under each pixel.
pub type Picks = Vec<Option<(u32, u32)>>;

struct Target {
    image: Raster,
    /// One over the distance: larger is nearer.
    depth: Vec<f32>,
    picks: Picks,
    focal: f32,
}

/// A point on screen: position and one over its distance.
type Point = [f32; 3];

impl Target {
    fn project(&self, p: Vec3) -> Point {
        let w = 1.0 / p[2];
        [
            self.image.width as f32 / 2.0 + p[0] * self.focal * w,
            self.image.height as f32 / 2.0 - p[1] * self.focal * w,
            w,
        ]
    }

    fn triangle(&mut self, points: [Point; 3], light: [f32; 3], color: [u8; 3], id: (u32, u32)) {
        let [a, b, c] = points;
        let area = (b[0] - a[0]) * (c[1] - a[1]) - (b[1] - a[1]) * (c[0] - a[0]);
        if area.abs() < 1e-6 {
            return;
        }
        let (w, h) = (self.image.width, self.image.height);
        let x0 = a[0].min(b[0]).min(c[0]).floor().max(0.0) as usize;
        let y0 = a[1].min(b[1]).min(c[1]).floor().max(0.0) as usize;
        let x1 = (a[0].max(b[0]).max(c[0]).ceil().max(0.0) as usize).min(w);
        let y1 = (a[1].max(b[1]).max(c[1]).ceil().max(0.0) as usize).min(h);
        for y in y0..y1 {
            for x in x0..x1 {
                let (px, py) = (x as f32 + 0.5, y as f32 + 0.5);
                let edge = |p: Point, q: Point| {
                    ((q[0] - p[0]) * (py - p[1]) - (q[1] - p[1]) * (px - p[0])) / area
                };
                let (u, v, t) = (edge(b, c), edge(c, a), edge(a, b));
                if u < -1e-5 || v < -1e-5 || t < -1e-5 {
                    continue;
                }
                let depth = u * a[2] + v * b[2] + t * c[2];
                let i = y * w + x;
                if depth <= self.depth[i] {
                    continue;
                }
                self.depth[i] = depth;
                self.picks[i] = Some(id);
                let shade = u * light[0] + v * light[1] + t * light[2];
                let out = &mut self.image.pixels[i * 4..i * 4 + 3];
                for (o, base) in out.iter_mut().zip(color) {
                    *o = (f32::from(base) * shade).min(255.0) as u8;
                }
            }
        }
    }

    /// A line in view space, hidden by what is in front of it.
    fn line(&mut self, mut a: Vec3, mut b: Vec3, color: [u8; 3], width: usize) {
        if a[2] < NEAR && b[2] < NEAR {
            return;
        }
        if a[2] < NEAR {
            std::mem::swap(&mut a, &mut b);
        }
        if b[2] < NEAR {
            let t = (a[2] - NEAR) / (a[2] - b[2]);
            b = add(a, scale(sub(b, a), t));
        }
        let (p, q) = (self.project(a), self.project(b));
        let steps = (q[0] - p[0]).abs().max((q[1] - p[1]).abs()).ceil();
        // A point far outside the picture would make an endless loop.
        let steps = steps.clamp(1.0, 8192.0) as usize;
        for s in 0..=steps {
            let t = s as f32 / steps as f32;
            let x = p[0] + (q[0] - p[0]) * t;
            let y = p[1] + (q[1] - p[1]) * t;
            let depth = (p[2] + (q[2] - p[2]) * t) * 1.004;
            for d in 0..width * width {
                let (x, y) = (
                    x as isize + (d % width) as isize,
                    y as isize + (d / width) as isize,
                );
                if x < 0
                    || y < 0
                    || x >= self.image.width as isize
                    || y >= self.image.height as isize
                {
                    continue;
                }
                let i = y as usize * self.image.width + x as usize;
                if depth >= self.depth[i] {
                    self.image.pixels[i * 4..i * 4 + 3].copy_from_slice(&color);
                }
            }
        }
    }
}

/// Cuts a polygon where it passes behind the camera.
fn clip(points: &[(Vec3, f32)]) -> Vec<(Vec3, f32)> {
    let mut out = Vec::with_capacity(points.len() + 2);
    for (i, &a) in points.iter().enumerate() {
        let b = points[(i + 1) % points.len()];
        let (inside, next) = (a.0[2] >= NEAR, b.0[2] >= NEAR);
        if inside {
            out.push(a);
        }
        if inside != next {
            let t = (NEAR - a.0[2]) / (b.0[2] - a.0[2]);
            out.push((add(a.0, scale(sub(b.0, a.0), t)), a.1 + (b.1 - a.1) * t));
        }
    }
    out
}

/// Head and tail of every bone in the world.
pub fn bone_lines(object: &crate::scene::Object, time: f32) -> Vec<(Vec3, Vec3)> {
    let pose = object.pose_at(time);
    object
        .bones
        .iter()
        .enumerate()
        .map(|(i, bone)| {
            let end = |p| crate::scene::place(object.follow(i, &pose, p), &pose);
            (end(bone.head), end(bone.tail))
        })
        .collect()
}

/// Screen position, in pixels, of a point of the world.
pub fn on_screen(camera: &Camera, width: f32, height: f32, p: Vec3) -> Option<[f32; 2]> {
    let d = sub(p, camera.position());
    let [right, up, forward] = camera.axes();
    let z = dot(d, forward);
    (z > NEAR).then(|| {
        let k = Camera::focal(height) / z;
        [
            width / 2.0 + dot(d, right) * k,
            height / 2.0 - dot(d, up) * k,
        ]
    })
}

pub fn render(
    scene: &Scene,
    camera: &Camera,
    width: usize,
    height: usize,
    options: Options,
) -> (Raster, Picks) {
    let [r, g, b] = scene.background;
    let image = Raster::filled(width, height, [r, g, b, 255]);
    let (width, height) = (image.width, image.height);
    let mut target = Target {
        depth: vec![0.0; width * height],
        picks: vec![None; width * height],
        focal: Camera::focal(height as f32),
        image,
    };
    let eye = camera.position();
    let [right, up, forward] = camera.axes();
    let view = |p: Vec3| {
        let d = sub(p, eye);
        [dot(d, right), dot(d, up), dot(d, forward)]
    };
    let sun = scene.light();

    for (index, object) in scene.objects.iter().enumerate() {
        if !object.visible {
            continue;
        }
        let world = object.vertices_at(options.time);
        let normals: Vec<Vec3> = object
            .mesh
            .faces
            .iter()
            .map(|f| {
                let mut n = [0.0; 3];
                for (i, &a) in f.iter().enumerate() {
                    let q = world[f[(i + 1) % f.len()] as usize];
                    n = add(n, crate::math::cross(world[a as usize], q));
                }
                normalize(n)
            })
            .collect();
        let mut vertex_normals = vec![[0.0; 3]; world.len()];
        if object.smooth {
            for (face, normal) in object.mesh.faces.iter().zip(&normals) {
                for &i in face {
                    vertex_normals[i as usize] = add(vertex_normals[i as usize], *normal);
                }
            }
        }
        for (f, face) in object.mesh.faces.iter().enumerate() {
            let normal = normals[f];
            // Seen from behind (an open mesh), the face is lit on that side.
            let towards = sub(eye, world[face[0] as usize]);
            let side = if dot(normal, towards) < 0.0 {
                -1.0
            } else {
                1.0
            };
            let lit = |n: Vec3| 0.28 + 0.78 * dot(scale(n, side), sun).max(0.0);
            let corners: Vec<(Vec3, f32)> = face
                .iter()
                .map(|&i| {
                    let n = if object.smooth {
                        normalize(vertex_normals[i as usize])
                    } else {
                        normal
                    };
                    (view(world[i as usize]), lit(n))
                })
                .collect();
            let corners = clip(&corners);
            if corners.len() < 3 {
                continue;
            }
            let selected = options.selected == Some(index) && options.face == Some(f);
            let color = if selected {
                [255, 170, 40]
            } else {
                object.color
            };
            let points: Vec<Point> = corners.iter().map(|c| target.project(c.0)).collect();
            for k in 1..corners.len() - 1 {
                target.triangle(
                    [points[0], points[k], points[k + 1]],
                    [corners[0].1, corners[k].1, corners[k + 1].1],
                    color,
                    (index as u32, f as u32),
                );
            }
        }
        if options.selected == Some(index) && options.edges {
            for face in &object.mesh.faces {
                for (i, &a) in face.iter().enumerate() {
                    let b = face[(i + 1) % face.len()];
                    target.line(
                        view(world[a as usize]),
                        view(world[b as usize]),
                        [255, 150, 30],
                        1,
                    );
                }
            }
        }
    }

    if options.grid {
        for i in -10..=10 {
            let t = i as f32;
            let (x, z) = if i == 0 {
                ([200, 80, 90], [80, 120, 220])
            } else {
                ([70, 74, 92], [70, 74, 92])
            };
            target.line(view([-10.0, 0.0, t]), view([10.0, 0.0, t]), x, 1);
            target.line(view([t, 0.0, -10.0]), view([t, 0.0, 10.0]), z, 1);
        }
    }

    // Bones show through the mesh.
    if options.bones {
        if let Some(object) = options.selected.and_then(|i| scene.objects.get(i)) {
            target.depth.fill(0.0);
            for (i, (head, tail)) in bone_lines(object, options.time).into_iter().enumerate() {
                let color = if options.bone == Some(i) {
                    [255, 220, 60]
                } else {
                    [235, 240, 255]
                };
                target.line(view(head), view(tail), color, 3);
                target.line(view(head), view(head), [255, 90, 120], 7);
            }
        }
    }

    // A two pixel outline around the selection.
    if let (Some(selected), false) = (options.selected, options.edges) {
        let inside = |x: isize, y: isize| {
            x >= 0
                && y >= 0
                && x < width as isize
                && y < height as isize
                && target.picks[y as usize * width + x as usize]
                    .is_some_and(|p| p.0 as usize == selected)
        };
        for y in 0..height as isize {
            for x in 0..width as isize {
                if !inside(x, y)
                    && [(-2, 0), (2, 0), (0, -2), (0, 2), (-1, -1), (1, 1)]
                        .iter()
                        .any(|&(dx, dy)| inside(x + dx, y + dy))
                {
                    let i = (y as usize * width + x as usize) * 4;
                    target.image.pixels[i..i + 3].copy_from_slice(&[255, 160, 40]);
                }
            }
        }
    }
    (target.image, target.picks)
}

/// A finished picture without editor marks, smoothed by rendering at twice the size.
pub fn photo(scene: &Scene, camera: &Camera, width: usize, height: usize, time: f32) -> Raster {
    let options = Options {
        time,
        ..Options::default()
    };
    let (big, _) = render(scene, camera, width * 2, height * 2, options);
    let mut out = Raster::new(width, height);
    for y in 0..out.height {
        for x in 0..out.width {
            let mut sum = [0u32; 4];
            for (dx, dy) in [(0, 0), (1, 0), (0, 1), (1, 1)] {
                let p = big.pixel(x * 2 + dx, y * 2 + dy);
                for c in 0..4 {
                    sum[c] += u32::from(p[c]);
                }
            }
            out.set_pixel(x, y, sum.map(|v| (v / 4) as u8));
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn nearer_things_hide_farther_ones() {
        let mut scene = Scene::default();
        let camera = Camera {
            yaw: 0.0,
            pitch: 0.0,
            ..Camera::default()
        };
        let mut front = scene.objects[0].clone();
        front.position = [0.0, 1.0, 3.0];
        front.scale = [0.3; 3];
        front.color = [255, 0, 0];
        scene.objects.push(front);
        let options = Options {
            grid: true,
            selected: Some(1),
            ..Options::default()
        };
        let (image, picks) = render(&scene, &camera, 160, 90, options);
        assert_eq!(picks[45 * 160 + 80], Some((1, 0)));
        assert_eq!(picks[0], None);
        let centre = image.pixel(80, 45);
        assert!(centre[0] > 80 && centre[1] == 0);
        assert_eq!(photo(&scene, &camera, 40, 30, 0.0).width, 40);
        // Standing inside an object must not break the projection.
        let inside = Camera {
            distance: 0.1,
            ..camera
        };
        render(&scene, &inside, 64, 64, options);
    }
}
