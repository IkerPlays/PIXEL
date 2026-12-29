//! Models through the interface: pick, extrude, undo, save and export.

use egui::{pos2, Event, Modifiers, PointerButton};
use pixel_3d::mesh::Primitive;
use pixel_3d::{App, Tool};
use pixel_ui::testing::Harness;
use pixel_ui::PixelApp;

fn click(h: &mut Harness<App>, x: f32, y: f32) {
    let button = |pressed| Event::PointerButton {
        pos: pos2(x, y),
        button: PointerButton::Primary,
        pressed,
        modifiers: Modifiers::NONE,
    };
    h.frame(vec![Event::PointerMoved(pos2(x, y))]);
    h.frame(vec![button(true)]);
    h.frame(vec![button(false)]);
}

#[test]
fn model_and_export() {
    let dir = std::env::temp_dir().join(format!("pixel-3d-test-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let mut h = Harness::new(App::default(), 1280.0, 800.0);
    h.frame(Vec::new());
    h.host.app.selected = None;
    h.host.app.face_mode = true;
    h.frame(Vec::new());
    // The camera looks at the cube, which is in the middle of the window.
    click(&mut h, 640.0, 420.0);
    let app = &mut h.host.app;
    assert_eq!(app.selected, Some(0));
    assert!(app.face.is_some());
    app.extrude();
    app.commit();
    assert_eq!(app.scene.objects[0].mesh.faces.len(), 10);
    app.undo();
    assert_eq!(app.scene.objects[0].mesh.faces.len(), 6);
    app.redo();

    app.face_mode = false;
    app.face = None;
    app.add(Primitive::Sphere);
    app.tool = Tool::Move;
    let before = app.scene.objects[1].position;
    h.drag(pos2(640.0, 420.0), pos2(760.0, 420.0));
    assert_ne!(h.host.app.scene.objects[1].position, before);

    for (tag, name) in [("save", "m"), ("obj", "m"), ("stl", "m"), ("render", "m")] {
        h.host
            .app
            .file_chosen(tag, dir.join(name), &mut h.host.shell);
    }
    for _ in 0..6000 {
        h.frame(Vec::new());
        if !h.host.app.busy() {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(10));
    }
    assert_eq!(
        pixel_media::images::dimensions(&dir.join("m.png")).unwrap(),
        (1920, 1080)
    );
    assert!(dir.join("m.stl").metadata().unwrap().len() > 84);

    let mut other = Harness::new(App::default(), 390.0, 780.0);
    other
        .host
        .app
        .file_chosen("open", dir.join("m.pixel"), &mut other.host.shell);
    other.frame(Vec::new());
    assert_eq!(other.host.app.scene, h.host.app.scene);
    other.host.app.selected = None;
    other
        .host
        .app
        .file_dropped(dir.join("m.obj"), &mut other.host.shell);
    assert_eq!(other.host.app.scene.objects.len(), 4);
    std::fs::remove_dir_all(dir).unwrap();
}

#[test]
fn rig_animate_and_export() {
    let dir = std::env::temp_dir().join(format!("pixel-3d-rig-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let mut h = Harness::new(App::default(), 1280.0, 800.0);
    h.frame(Vec::new());
    let app = &mut h.host.app;
    app.scene.duration = 1.0;
    app.scene.objects[0].add_spine(3);
    app.bone_mode = true;
    app.bone = Some(2);
    app.toggle_key();
    app.time = 1.0;
    app.tool = Tool::Rotate;
    app.toggle_key();
    h.drag(pos2(640.0, 300.0), pos2(720.0, 300.0));
    let cube = &h.host.app.scene.objects[0];
    assert_eq!(cube.keys.len(), 2);
    assert!(cube.pose_at(1.0).bones[2][2] != 0.0);
    assert_ne!(cube.vertices_at(0.0), cube.vertices_at(1.0));

    h.host
        .app
        .file_chosen("save", dir.join("r"), &mut h.host.shell);
    h.host
        .app
        .file_chosen("gif", dir.join("r"), &mut h.host.shell);
    for _ in 0..6000 {
        h.frame(Vec::new());
        if !h.host.app.busy() {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(10));
    }
    assert!(std::fs::read(dir.join("r.gif"))
        .unwrap()
        .starts_with(b"GIF89a"));
    let mut other = Harness::new(App::default(), 390.0, 780.0);
    other
        .host
        .app
        .file_chosen("open", dir.join("r.pixel"), &mut other.host.shell);
    other.frame(Vec::new());
    assert_eq!(other.host.app.scene, h.host.app.scene);
    std::fs::remove_dir_all(dir).unwrap();
}

#[test]
fn a_mirrored_copy_reflects_every_vertex() {
    let mut app = pixel_3d::App::default();
    app.add(pixel_3d::mesh::Primitive::Cone);
    let index = app.scene.objects.len() - 1;
    let object = &mut app.scene.objects[index];
    object.position = [2.0, 1.0, 0.5];
    object.rotation = [10.0, 30.0, 40.0];
    app.mirror_copy();
    let [a, b] = [index, index + 1].map(|i| &app.scene.objects[i]);
    for (p, q) in a.vertices_at(0.0).iter().zip(b.vertices_at(0.0)) {
        let diff = (p[0] + q[0]).abs() + (p[1] - q[1]).abs() + (p[2] - q[2]).abs();
        assert!(diff < 1e-3, "{p:?} {q:?}");
    }
}

#[test]
fn every_primitive_is_a_valid_mesh_inside_its_box() {
    for primitive in pixel_3d::mesh::Primitive::ALL {
        let mesh = primitive.mesh();
        assert!(mesh.valid() && !mesh.faces.is_empty(), "{primitive:?}");
        let inside = mesh.vertices.iter().flatten().all(|v| v.abs() <= 1.41);
        assert!(inside, "{primitive:?}");
    }
}
