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
fn several_shapes_align_and_gradients_survive_svg() {
    let mut app = App::default();
    for (x, y) in [(10.0, 10.0), (300.0, 200.0)] {
        app.add_shape(pixel_vector::doc::rectangle([x, y], [x + 100.0, y + 50.0]));
    }
    app.doc.shapes[1].gradient = Some(pixel_vector::doc::Gradient {
        to: [0, 0, 0, 255],
        angle: 45.0,
        radial: false,
    });
    app.toggle(0);
    assert_eq!(app.selection(), vec![0, 1]);
    app.align(0, 0);
    assert_eq!(app.doc.shapes[1].bounds().unwrap().0[0], 10.0);
    app.duplicate();
    assert_eq!(app.selection(), vec![2, 3]);
    app.delete();
    assert_eq!(app.doc.shapes.len(), 2);

    let text = pixel_vector::svg::write(&app.doc);
    let back = pixel_vector::svg::read(text.as_bytes()).unwrap();
    // The page background is the first shape read back.
    let gradient = back.shapes[2].gradient.unwrap();
    assert!((gradient.angle - 45.0).abs() < 1.0);
    assert_eq!(gradient.to, [0, 0, 0, 255]);

    app.doc.shapes[1].gradient.as_mut().unwrap().radial = true;
    let text = pixel_vector::svg::write(&app.doc);
    let back = pixel_vector::svg::read(text.as_bytes()).unwrap();
    assert!(back.shapes[2].gradient.unwrap().radial);
}

#[test]
fn shift_click_adds_to_the_selection() {
    let mut h = Harness::new(App::default(), 1280.0, 800.0);
    h.frame(Vec::new());
    h.host.app.set_tool(Tool::Rectangle);
    drag(&mut h, pos2(440.0, 250.0), pos2(540.0, 350.0));
    drag(&mut h, pos2(700.0, 450.0), pos2(800.0, 550.0));
    h.host.app.set_tool(Tool::Select);
    let click = |h: &mut Harness<App>, at| {
        let button = |pressed| egui::Event::PointerButton {
            pos: at,
            button: egui::PointerButton::Primary,
            pressed,
            modifiers: h.modifiers,
        };
        let events = [button(true), button(false)];
        h.frame(vec![egui::Event::PointerMoved(at)]);
        for event in events {
            h.frame(vec![event]);
        }
    };
    click(&mut h, pos2(490.0, 300.0));
    assert_eq!(h.host.app.selection(), vec![0]);
    h.modifiers = egui::Modifiers::SHIFT;
    click(&mut h, pos2(750.0, 500.0));
    assert_eq!(h.host.app.selection(), vec![0, 1]);
}

#[test]
fn combining_cuts_a_hole_and_breaking_apart_undoes_it() {
    let mut app = App::default();
    app.add_shape(pixel_vector::doc::rectangle([0.0, 0.0], [100.0, 100.0]));
    app.add_shape(pixel_vector::doc::ellipse([25.0, 25.0], [75.0, 75.0]));
    app.toggle(0);
    app.combine();
    assert_eq!(app.doc.shapes.len(), 1);
    let ring = &app.doc.shapes[0];
    assert!(ring.hit([10.0, 10.0], 0.0) && !ring.hit([50.0, 50.0], 0.0));
    app.break_apart();
    assert_eq!(app.selection(), vec![0, 1]);
}

#[test]
fn text_uses_a_loaded_font() {
    let mut app = App::default();
    let dir = std::env::temp_dir().join(format!("pixel-vector-font-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("broken.ttf"), b"not a font").unwrap();
    assert!(app.load_font(&dir.join("broken.ttf")).is_err());
    let regular = concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../shared/fonts/Inter-Regular.otf"
    );
    app.add_text("I", 200.0);
    app.load_font(std::path::Path::new(regular)).unwrap();
    app.add_text("I", 200.0);
    let width = |i: usize| {
        let (a, b) = app.doc.shapes[i].bounds().unwrap();
        b[0] - a[0]
    };
    // The regular weight is thinner than the default one.
    assert!(width(1) < width(0));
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

#[test]
fn shapes_are_united_cut_and_intersected() {
    use pixel_vector::boolean::{apply, Operation};
    use pixel_vector::doc::{rectangle, Shape};
    let square = |x: f32| Shape::new("s", vec![rectangle([x, 0.0], [x + 10.0, 10.0])]);
    let (a, b) = (square(0.0), square(5.0));
    let area = |operation, other: &Shape| {
        let total: f32 = apply(operation, &a, &[other])
            .iter()
            .map(|c| {
                c.segments()
                    .map(|[p, _, _, q]| (p[0] * q[1] - q[0] * p[1]) / 2.0)
                    .sum::<f32>()
            })
            .sum();
        total.abs().round()
    };
    assert_eq!(area(Operation::Unite, &b), 150.0);
    assert_eq!(area(Operation::Subtract, &b), 50.0);
    assert_eq!(area(Operation::Intersect, &b), 50.0);
    // A square inside leaves a hole, whose area counts against the outline.
    let inside = Shape::new("i", vec![rectangle([2.0, 2.0], [8.0, 8.0])]);
    assert_eq!(apply(Operation::Subtract, &a, &[&inside]).len(), 2);
    assert_eq!(area(Operation::Subtract, &inside), 64.0);
    assert!(apply(Operation::Intersect, &a, &[&square(50.0)]).is_empty());
}

#[test]
fn dashed_outlines_are_drawn_and_survive_svg() {
    use pixel_vector::doc::{rectangle, Document, Shape};
    use pixel_vector::{render, svg};
    let mut shape = Shape::new("s", vec![rectangle([10.0, 10.0], [90.0, 90.0])]);
    shape.fill = None;
    shape.stroke = Some([0, 0, 0, 255]);
    let mut doc = Document {
        width: 100,
        height: 100,
        ..Document::default()
    };
    doc.shapes = vec![shape];
    let solid = render::picture(&doc);
    doc.shapes[0].dash = 10.0;
    assert_ne!(render::picture(&doc).pixels, solid.pixels);
    let text = svg::write(&doc);
    assert!(text.contains("stroke-dasharray=\"10.00 10.00\""));
    let back = svg::read(text.as_bytes()).unwrap();
    // The page background comes first.
    assert!((back.shapes.last().unwrap().dash - 10.0).abs() < 0.01);
}
