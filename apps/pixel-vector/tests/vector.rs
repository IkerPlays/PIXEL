//! Draws with the pointer, saves, and goes through SVG and back.

use egui::{pos2, Pos2};
use pixel_ui::testing::Harness;
use pixel_ui::PixelApp;
use pixel_vector::{App, Tool};

fn drag(h: &mut Harness<App>, from: Pos2, to: Pos2) {
    h.drag(from, to);
    h.frame(Vec::new());
}

#[test]
fn draw_edit_save_and_exchange() {
    let dir = std::env::temp_dir().join(format!("pixel-vector-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let mut h = Harness::new(App::default(), 1280.0, 800.0);
    h.frame(Vec::new());
    h.host.app.set_tool(Tool::Ellipse);
    drag(&mut h, pos2(520.0, 300.0), pos2(720.0, 500.0));
    assert_eq!(h.host.app.doc.shapes.len(), 1);
    let before = h.host.app.doc.shapes[0].bounds().unwrap();
    h.host.app.set_tool(Tool::Select);
    drag(&mut h, pos2(620.0, 400.0), pos2(660.0, 400.0));
    let after = h.host.app.doc.shapes[0].bounds().unwrap();
    assert!(after.0[0] > before.0[0] + 1.0);
    h.host.app.undo();
    assert_eq!(h.host.app.doc.shapes[0].bounds().unwrap(), before);
    h.host.app.redo();

    let app = &mut h.host.app;
    app.add_text("Hola\nMundo", 120.0);
    let letters = app.doc.shapes[1].contours.len();
    assert!(letters > 8, "letters and their holes: {letters}");

    for name in ["out.svg", "out.png"] {
        let tag = name.rsplit('.').next().unwrap();
        h.host
            .app
            .file_chosen(tag, dir.join(name), &mut h.host.shell);
        assert!(dir.join(name).is_file());
    }
    let (w, height) = pixel_media::images::dimensions(&dir.join("out.png")).unwrap();
    assert_eq!((w, height), (1024, 1024));

    let app = &mut h.host.app;
    app.save_project(&dir.join("logo")).unwrap();
    let shapes = app.doc.shapes.clone();
    let mut other = App::default();
    other.open_project(&dir.join("logo.pixel")).unwrap();
    assert_eq!(other.doc.shapes, shapes);

    other.import_svg(&dir.join("out.svg")).unwrap();
    // The page background comes back as its own rectangle.
    assert_eq!(other.doc.shapes.len(), 3);
    let (a, b) = other.doc.shapes[2].bounds().unwrap();
    let (c, d) = shapes[1].bounds().unwrap();
    assert!((a[0] - c[0]).abs() < 0.5 && (b[1] - d[1]).abs() < 0.5);
    std::fs::remove_dir_all(dir).unwrap();
}

#[test]
fn every_tool_lays_out_narrow() {
    let mut h = Harness::new(App::default(), 390.0, 780.0);
    for tool in [Tool::Pen, Tool::Node, Tool::Star, Tool::Select] {
        h.host.app.set_tool(tool);
        drag(&mut h, pos2(150.0, 300.0), pos2(250.0, 380.0));
    }
}
