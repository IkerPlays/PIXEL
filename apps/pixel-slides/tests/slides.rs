use pixel_slides::deck::{chart_values, pdf, wrap, Layout, HEIGHT, WIDTH};
use pixel_slides::App;
use pixel_ui::testing::Harness;

#[test]
fn text_wraps_and_charts_read_their_values() {
    let lines = wrap("one two three four five six seven eight", 40.0, 200);
    assert!(lines.len() > 2);
    assert_eq!(lines.join(" "), "one two three four five six seven eight");
    assert_eq!(wrap("", 40.0, 200), [""]);
    let values = chart_values("a: 3\nno number\nb : 1,5\nc: nan");
    assert_eq!(values, [("a".to_owned(), 3.0), ("b".to_owned(), 1.5)]);
}

#[test]
fn slides_are_drawn_reordered_saved_and_exported() {
    let mut app = App::default();
    app.deck.slides[0].title = "Hello".into();
    app.add(false);
    app.deck.slides[1].layout = Layout::Chart;
    app.deck.slides[1].body = "x: 1\ny: 2".into();
    let first = app.render(0);
    assert_eq!((first.width, first.height), (WIDTH, HEIGHT));
    assert_ne!(first.pixels, app.render(1).pixels);
    app.reorder(false);
    assert_eq!(app.deck.slides[1].title, "Hello");
    app.commit();
    app.remove();
    app.undo();
    assert_eq!(app.deck.slides.len(), 2);

    let out = app.export_pdf().unwrap();
    assert!(out.starts_with(b"%PDF-1.4") && out.ends_with(b"%%EOF\n"));
    // Every entry of the table points at the object it says.
    let empty = pdf(&[vec![1, 2, 3]]);
    let text = String::from_utf8_lossy(&empty);
    let table = &text[text.find("xref").unwrap()..];
    for (i, line) in table.lines().skip(3).take(5).enumerate() {
        let at: usize = line[..10].parse().unwrap();
        assert!(empty[at..].starts_with(format!("{} 0 obj", i + 1).as_bytes()));
    }

    let dir = std::env::temp_dir().join(format!("pixel-slides-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let png = dir.join("p.png");
    pixel_media::images::save_png(&first, &png).unwrap();
    app.add_picture(&png).unwrap();
    app.save_project(&dir.join("d")).unwrap();
    let mut back = App::default();
    back.open_project(&dir.join("d.pixel")).unwrap();
    assert_eq!(back.deck, app.deck);
    assert_eq!(back.pictures, app.pictures);
    std::fs::remove_dir_all(dir).unwrap();
}

#[test]
fn editor_and_presentation_lay_out() {
    for width in [1280.0, 420.0] {
        let mut h = Harness::new(App::default(), width, 800.0);
        assert!(h.frame(Vec::new()) > 5);
        h.host.app.presenting = true;
        assert!(h.frame(Vec::new()) > 5);
    }
}
