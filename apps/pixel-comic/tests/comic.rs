use pixel_comic::page::{panels, script, Kind, HEIGHT, LAYOUTS, WIDTH};
use pixel_comic::{App, Item};
use pixel_ui::testing::Harness;

#[test]
fn layouts_fill_the_page_without_overlapping() {
    for rows in LAYOUTS {
        let list = panels(rows);
        assert_eq!(list.len(), rows.iter().sum::<usize>());
        for (i, a) in list.iter().enumerate() {
            let [x, y, w, h] = a.area;
            assert!(x >= 0.0 && y >= 0.0 && x + w <= WIDTH as f32 && y + h <= HEIGHT as f32);
            for b in &list[i + 1..] {
                let [bx, by, bw, bh] = b.area;
                assert!(x + w <= bx || bx + bw <= x || y + h <= by || by + bh <= y);
            }
        }
    }
}

#[test]
fn balloons_are_drawn_and_read_in_order() {
    let mut app = App::default();
    let empty = app.render(0);
    for (kind, _) in Kind::ALL {
        app.add_balloon(kind, "¡Hola!".into());
        let drawn = app.render(0);
        assert_ne!(drawn.pixels, empty.pixels, "{kind:?}");
        app.remove();
    }
    app.add_balloon(Kind::Speech, "second".into());
    app.add_balloon(Kind::Caption, "first".into());
    app.pages[0].balloons[1].area[1] = 10.0;
    assert!(script(&app.pages).contains("[Caption] first\n[Speech] second"));
}

#[test]
fn pictures_layouts_projects_and_archives() {
    let dir = std::env::temp_dir().join(format!("pixel-comic-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let png = dir.join("p.png");
    let red = pixel_renderer::Raster::filled(20, 20, [200, 0, 0, 255]);
    pixel_media::images::save_png(&red, &png).unwrap();
    let mut app = App::default();
    app.add_picture(&png).unwrap();
    assert_eq!(app.selected, Some(Item::Panel(0)));
    assert_eq!(app.render(0).pixel(100, 100), [200, 0, 0, 255]);
    app.commit();
    app.set_layout(&[1]);
    assert!(!app.pages[0].panels[0].picture.is_empty());
    app.undo();
    assert_eq!(app.pages[0].panels.len(), 4);
    app.add_page();
    let cbz = app.export_cbz().unwrap();
    let archive = zip::ZipArchive::new(std::io::Cursor::new(cbz)).unwrap();
    assert_eq!(archive.len(), 2);
    assert!(app.export_pdf().unwrap().starts_with(b"%PDF"));
    app.save_project(&dir.join("c")).unwrap();
    let mut back = App::default();
    back.open_project(&dir.join("c.pixel")).unwrap();
    assert_eq!(back.pages, app.pages);
    std::fs::remove_dir_all(dir).unwrap();
    for width in [1280.0, 420.0] {
        let mut app = App::default();
        app.add_balloon(Kind::Speech, "x".into());
        let mut h = Harness::new(app, width, 800.0);
        assert!(h.frame(Vec::new()) > 5);
    }
}

#[test]
fn pages_are_duplicated_and_reordered() {
    let mut app = App::default();
    let total = app.pages.len();
    let first = app.pages[0].clone();
    app.go(0);
    app.duplicate_page();
    assert_eq!((app.pages.len(), app.page), (total + 1, 1));
    assert_eq!(app.pages[1], first);
    app.go(0);
    app.add_page();
    let new = app.pages[1].clone();
    app.move_page(false);
    assert_eq!(app.page, 0);
    assert_eq!(app.pages[0], new);
    app.move_page(false);
    assert_eq!(app.page, 0);
    app.go(usize::MAX);
    app.move_page(true);
    assert_eq!(app.page + 1, app.pages.len());
}

#[test]
fn balloon_words_can_be_searched_in_the_pdf() {
    let mut app = App::default();
    app.add_balloon(Kind::Speech, "Hola".into());
    let pdf = app.export_pdf().unwrap();
    // "Hola" as the invisible layer writes it.
    assert!(String::from_utf8_lossy(&pdf)
        .to_lowercase()
        .contains("<486f6c61>"));
}

#[test]
fn a_tail_is_outlined_all_the_way() {
    let mut app = App::default();
    app.add_balloon(Kind::Speech, String::new());
    let b = &mut app.pages[0].balloons[0];
    b.area = [100.0, 100.0, 200.0, 120.0];
    b.tail = [200.0, 500.0];
    let picture = app.render(0);
    // Halfway down the tail there is ink on both of its sides.
    let row = 380 * picture.width;
    let dark = |x: usize| picture.pixels[(row + x) * 4] < 60;
    assert!((150..200).filter(|&x| dark(x)).count() >= 3);
    assert!((201..250).filter(|&x| dark(x)).count() >= 3);
}
