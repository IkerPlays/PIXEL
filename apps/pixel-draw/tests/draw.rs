//! Drives the real interface headlessly: paint, undo, export, project round trip.

use egui::pos2;
use pixel_draw::App;
use pixel_ui::testing::Harness;
use pixel_ui::PixelApp;

fn dark_pixels(app: &App) -> usize {
    let flat = app.doc.flatten();
    flat.pixels.chunks_exact(4).filter(|p| p[0] < 128).count()
}

#[test]
fn paint_undo_export_and_reopen() {
    let dir = std::env::temp_dir().join(format!("pixel-draw-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let mut h = Harness::new(App::default(), 1280.0, 800.0);
    for _ in 0..3 {
        assert!(h.frame(Vec::new()) > 20, "the interface paints");
    }
    assert_eq!(dark_pixels(&h.host.app), 0);
    assert!(!h.host.app.unsaved());

    h.drag(pos2(560.0, 400.0), pos2(720.0, 440.0));
    let painted = dark_pixels(&h.host.app);
    assert!(painted > 500, "only {painted} pixels painted");
    assert!(h.host.app.unsaved());

    let app = &mut h.host.app;
    app.editor.undo(&mut app.doc, &mut app.history);
    assert_eq!(dark_pixels(app), 0);
    app.editor.redo(&mut app.doc, &mut app.history);
    assert_eq!(dark_pixels(app), painted);

    app.file_chosen("save", dir.join("art"), &mut h.host.shell);
    app.file_chosen("export", dir.join("art"), &mut h.host.shell);
    assert!(!app.unsaved());
    let png = pixel_media::images::load(&dir.join("art.png")).unwrap();
    assert_eq!((png.width, png.height), (1280, 800));

    let mut other = App::default();
    other.file_chosen("open", dir.join("art.pixel"), &mut h.host.shell);
    assert_eq!(other.doc.flatten(), app.doc.flatten());
    other.file_dropped(dir.join("art.png"), &mut h.host.shell);
    assert_eq!(other.doc.layers.len(), 3);
    std::fs::remove_dir_all(dir).unwrap();
}

#[test]
fn narrow_screens_lay_out() {
    let mut h = Harness::new(App::default(), 390.0, 780.0);
    for _ in 0..3 {
        assert!(h.frame(Vec::new()) > 10);
    }
    assert!(h.host.shell.compact());
    h.drag(pos2(150.0, 340.0), pos2(240.0, 360.0));
    assert!(dark_pixels(&h.host.app) > 0);
}

#[test]
fn a_selection_limits_painting_and_can_be_emptied() {
    use pixel_ui::canvas::Tool;
    let mut h = Harness::new(App::default(), 1280.0, 800.0);
    for _ in 0..3 {
        h.frame(Vec::new());
    }
    h.host.app.editor.tool = Tool::Select;
    h.drag(pos2(600.0, 380.0), pos2(640.0, 420.0));
    let area = h.host.app.editor.selection.expect("a selection");

    h.host.app.editor.tool = Tool::Brush;
    h.drag(pos2(540.0, 400.0), pos2(720.0, 400.0));
    let painted = dark_pixels(&h.host.app);
    assert!(painted > 0);
    let flat = h.host.app.doc.flatten();
    for y in 0..flat.height {
        for x in 0..flat.width {
            let inside = x >= area.x0 && x < area.x1 && y >= area.y0 && y < area.y1;
            assert!(
                inside || flat.pixel(x, y)[0] >= 128,
                "paint outside at {x},{y}"
            );
        }
    }

    let app = &mut h.host.app;
    app.editor.clear_selection(&mut app.doc, &mut app.history);
    assert_eq!(dark_pixels(app), 0);
    app.editor.undo(&mut app.doc, &mut app.history);
    assert_eq!(dark_pixels(app), painted);

    // Moving takes the paint and the selection along.
    app.editor
        .nudge_selection(&mut app.doc, &mut app.history, [0, 100]);
    let moved = app.editor.selection.unwrap();
    assert_eq!((moved.x0, moved.y0), (area.x0, area.y0 + 100));
    assert_eq!(dark_pixels(app), painted);
    assert!(
        app.doc
            .flatten()
            .pixel(moved.x0 + 2, moved.y0 + moved.height() / 2)[0]
            < 128
    );
    app.editor
        .nudge_selection(&mut app.doc, &mut app.history, [-100_000, 0]);
    assert_eq!(app.editor.selection.unwrap().x0, 0);

    // Flipping twice gives back what there was.
    let before = app.doc.layers[app.doc.active].raster.clone();
    for _ in 0..2 {
        app.editor
            .flip_selection(&mut app.doc, &mut app.history, true);
        app.editor
            .flip_selection(&mut app.doc, &mut app.history, false);
    }
    assert!(app.doc.layers[app.doc.active].raster == before);

    let kept = app.editor.selection.unwrap();
    app.editor.crop_to_selection(&mut app.doc, &mut app.history);
    assert_eq!(
        (app.doc.width, app.doc.height),
        (kept.width(), kept.height())
    );
    app.editor.undo(&mut app.doc, &mut app.history);
    assert_eq!((app.doc.width, app.doc.height), (1280, 800));
}
