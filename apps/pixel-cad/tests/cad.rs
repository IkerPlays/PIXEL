use pixel_cad::drawing::{distance, Drawing, Shape};
use pixel_cad::{App, Tool};
use pixel_ui::testing::Harness;

#[test]
fn tools_build_shapes_from_points() {
    let mut app = App::default();
    app.tool = Tool::Line;
    app.place([0.0, 0.0]);
    app.place([10.0, 0.0]);
    app.place([10.0, 10.0]);
    assert_eq!(app.drawing.entities.len(), 2);
    app.tool = Tool::Circle;
    app.points.clear();
    app.place([0.0, 0.0]);
    app.place([3.0, 4.0]);
    assert!(matches!(app.drawing.entities[2].shape, Shape::Circle { radius, .. } if radius == 5.0));
    app.tool = Tool::Dimension;
    app.place([0.0, 0.0]);
    app.place([10.0, 0.0]);
    app.place([4.0, 7.0]);
    assert!(
        matches!(app.drawing.entities[3].shape, Shape::Dimension { offset, .. } if offset == 7.0)
    );
    app.commit();
    app.selected = Some(0);
    app.remove();
    app.undo();
    assert_eq!(app.drawing.entities.len(), 4);
}

#[test]
fn snapping_picking_and_exchange_files() {
    let mut app = App::default();
    app.add(Shape::Rect {
        a: [0.0, 0.0],
        b: [40.0, 20.0],
    });
    app.layer = 2;
    app.add(Shape::Dimension {
        a: [0.0, 0.0],
        b: [40.0, 0.0],
        offset: -8.0,
    });
    let d: &Drawing = &app.drawing;
    assert_eq!(d.snap([39.0, 19.5], 2.0, 5.0), [40.0, 20.0]);
    assert_eq!(d.snap([20.4, 19.5], 1.0, 5.0), [20.0, 20.0]);
    assert_eq!(d.snap([13.0, 8.0], 1.0, 5.0), [15.0, 10.0]);
    assert_eq!(d.pick([20.0, 20.5], 1.0), Some(0));
    assert_eq!(d.pick([20.0, -8.2], 1.0), Some(1));
    assert_eq!(d.pick([20.0, 10.0], 1.0), None);
    assert_eq!(d.bounds(), [0.0, -8.0, 40.0, 20.0]);
    assert_eq!(distance([0.0, 0.0], [3.0, 4.0]), 5.0);
    let dxf = d.dxf();
    assert_eq!(dxf.matches("\nLINE\n").count(), 7);
    assert!(dxf.contains("\nTEXT\n8\nDimensions\n") && dxf.ends_with("EOF\n"));
    let svg = d.svg();
    assert!(svg.contains("width=\"60mm\" height=\"48mm\""));
    assert!(svg.contains(">40</text>"));
    app.drawing.layers[2].visible = false;
    assert_eq!(app.drawing.dxf().matches("\nLINE\n").count(), 4);
}

#[test]
fn projects_round_trip_and_the_mouse_draws() {
    let dir = std::env::temp_dir().join(format!("pixel-cad-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let mut app = App::default();
    app.add(Shape::Line {
        a: [0.0, 0.0],
        b: [1.0, 2.0],
    });
    app.save_project(&dir.join("d")).unwrap();
    let mut back = App::default();
    back.open_project(&dir.join("d.pixel")).unwrap();
    assert_eq!(back.drawing, app.drawing);
    std::fs::remove_dir_all(dir).unwrap();
    for width in [1280.0, 420.0] {
        let mut h = Harness::new(App::default(), width, 800.0);
        assert!(h.frame(Vec::new()) > 5);
    }
    // Two clicks with the line tool make a line.
    let mut app = App::default();
    app.tool = Tool::Line;
    let mut h = Harness::new(app, 1280.0, 800.0);
    h.frame(Vec::new());
    for at in [egui::pos2(500.0, 300.0), egui::pos2(700.0, 400.0)] {
        let button = |pressed| egui::Event::PointerButton {
            pos: at,
            button: egui::PointerButton::Primary,
            pressed,
            modifiers: egui::Modifiers::NONE,
        };
        h.frame(vec![egui::Event::PointerMoved(at)]);
        h.frame(vec![button(true)]);
        h.frame(vec![button(false)]);
    }
    assert_eq!(h.host.app.drawing.entities.len(), 1);
}

#[test]
fn dxf_files_are_read_back() {
    let mut app = App::default();
    app.add(Shape::Rect {
        a: [0.0, 0.0],
        b: [4.0, 2.0],
    });
    app.add(Shape::Circle {
        center: [1.0, 1.0],
        radius: 0.5,
    });
    let (shapes, skipped) = pixel_cad::drawing::read_dxf(&app.drawing.dxf());
    assert_eq!((shapes.len(), skipped), (5, 0));
    let text =
        "0\nSECTION\n2\nENTITIES\n0\nLWPOLYLINE\n70\n1\n10\n0\n20\n0\n10\n5\n20\n0\n10\n5\n20\n5\n\
                0\nSPLINE\n10\n1\n0\nCIRCLE\n10\n1\n20\nx\n40\n2\n0\nENDSEC\n0\nEOF\n";
    let (shapes, skipped) = pixel_cad::drawing::read_dxf(text);
    assert_eq!((shapes.len(), skipped), (3, 2));
    assert_eq!(
        pixel_cad::drawing::read_dxf("garbage\n\u{0}"),
        (Vec::new(), 0)
    );
}

#[test]
fn dxf_arcs_and_bulges_stay_arcs() {
    use pixel_cad::drawing::read_dxf;
    let entities = |body: &str| format!("0\nSECTION\n2\nENTITIES\n{body}0\nENDSEC\n");
    let near = |p: [f32; 2], q: [f32; 2]| (p[0] - q[0]).hypot(p[1] - q[1]) < 1e-3;
    let ends = |shape: &Shape| {
        let pieces = shape.segments();
        (pieces[0].0, pieces[pieces.len() - 1].1)
    };
    // A quarter circle from 0 to 90 degrees.
    let (arc, skipped) = read_dxf(&entities("0\nARC\n10\n0\n20\n0\n40\n10\n50\n0\n51\n90\n"));
    assert_eq!((arc.len(), skipped), (1, 0));
    let (a, b) = ends(&arc[0]);
    assert!(near(a, [10.0, 0.0]) && near(b, [0.0, 10.0]));
    // A bulge of 1 is half a circle, counter-clockwise, so it dips below.
    let (half, _) = read_dxf(&entities(
        "0\nLWPOLYLINE\n10\n0\n20\n0\n42\n1\n10\n2\n20\n0\n",
    ));
    assert_eq!(half.len(), 1);
    let (a, b) = ends(&half[0]);
    assert!(near(a, [0.0, 0.0]) && near(b, [2.0, 0.0]));
    assert!(near(half[0].snaps()[1], [1.0, -1.0]), "{:?}", half[0]);
}

#[test]
fn arcs_are_drawn_by_three_points_and_exported() {
    use pixel_cad::drawing::read_dxf;
    let mut app = App::default();
    app.tool = Tool::Arc;
    // Clockwise over the top: stored the other way round, same curve.
    for p in [[-10.0, 0.0], [0.0, 10.0], [10.0, 0.0]] {
        app.place(p);
    }
    let Some(Shape::Arc {
        center,
        radius,
        start,
        sweep,
    }) = app.drawing.entities.first().map(|e| e.shape)
    else {
        panic!("no arc");
    };
    assert!(center[0].abs() < 1e-3 && center[1].abs() < 1e-3);
    assert!((radius - 10.0).abs() < 1e-3 && start.abs() < 1e-3 && (sweep - 180.0).abs() < 1e-2);
    let [_, bottom, _, top] = app.drawing.bounds();
    assert!(
        bottom.abs() < 1e-3 && (top - 10.0).abs() < 1e-2,
        "{bottom} {top}"
    );
    assert!(app.drawing.svg().contains("A 10 10 0 0 0"));
    let (read, skipped) = read_dxf(&app.drawing.dxf());
    assert_eq!((read.len(), skipped), (1, 0));
    assert!((read[0].distance([0.0, 10.0])).abs() < 0.1);
    // Three points in a line make nothing.
    for p in [[0.0, 0.0], [1.0, 1.0], [2.0, 2.0]] {
        app.place(p);
    }
    assert_eq!(app.drawing.entities.len(), 1);
}

#[test]
fn shapes_turn_mirror_and_duplicate() {
    let ends = |s: Shape| {
        let lines = s.segments();
        let (first, last) = (lines[0].0, lines[lines.len() - 1].1);
        [first, last].map(|p| [p[0].round(), p[1].round()])
    };
    let arc = Shape::Arc {
        center: [0.0, 0.0],
        radius: 10.0,
        start: 0.0,
        sweep: 90.0,
    };
    assert_eq!(ends(arc.turned([0.0, 0.0])), [[0.0, 10.0], [-10.0, 0.0]]);
    assert_eq!(
        ends(arc.mirrored([0.0, 0.0], true)),
        [[0.0, 10.0], [-10.0, 0.0]]
    );
    assert_eq!(
        ends(arc.mirrored([0.0, 0.0], false)),
        [[0.0, -10.0], [10.0, 0.0]]
    );
    let line = Shape::Line {
        a: [0.0, 0.0],
        b: [4.0, 0.0],
    };
    assert_eq!(
        line.turned(line.middle()),
        Shape::Line {
            a: [2.0, -2.0],
            b: [2.0, 2.0]
        }
    );
    let mut app = App::default();
    app.add(line);
    app.selected = Some(0);
    app.duplicate();
    assert_eq!(app.selected, Some(1));
    assert_ne!(app.drawing.entities[1].shape, line);
}
