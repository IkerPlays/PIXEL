use pixel_slides::deck::{chart_values, Layout, HEIGHT, WIDTH};
use pixel_slides::App;
use pixel_ui::testing::Harness;

#[test]
fn charts_read_their_values() {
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

#[test]
fn two_columns_split_the_text() {
    use pixel_slides::deck::{columns, render, Layout, Slide, Theme};
    assert_eq!(columns("a\n---\nb\nc"), ["a".to_owned(), "b\nc".to_owned()]);
    assert_eq!(columns("a\nb\nc"), ["a\nb".to_owned(), "c".to_owned()]);
    let slide = Slide {
        layout: Layout::Columns,
        body: "- left\n---\n- right".into(),
        ..Slide::default()
    };
    let drawn = render(&slide, Theme::Night, None, 1);
    let empty = render(
        &Slide {
            body: String::new(),
            ..slide
        },
        Theme::Night,
        None,
        1,
    );
    let changed = |from: usize, to: usize| {
        (210..300).any(|y| (from..to).any(|x| drawn.pixel(x, y) != empty.pixel(x, y)))
    };
    assert!(changed(90, 600) && changed(670, 1200) && !changed(620, 660));
}

#[test]
fn the_pdf_knows_where_the_text_is() {
    use pixel_slides::deck::{draw, Layout, Slide, Theme};
    let slide = Slide {
        layout: Layout::Content,
        title: "Plan".into(),
        body: "- first".into(),
        ..Slide::default()
    };
    let (_, text) = draw(&slide, Theme::Night, None, 1);
    let words: Vec<&str> = text.iter().map(|l| l.text.as_str()).collect();
    assert_eq!(words, ["Plan", "first"]);
    // Inside the page, the title above the text.
    assert!(text[0].y > text[1].y && text[1].y > 0.0 && text[0].y < 540.0);
}

#[test]
fn long_text_shrinks_instead_of_losing_words() {
    use pixel_slides::deck::{draw, Layout, Slide, Theme};
    let title = "palabra ".repeat(12) + "final";
    let body = (1..=14)
        .map(|i| format!("- punto{i}\n"))
        .collect::<String>();
    for layout in [Layout::Title, Layout::Content] {
        let slide = Slide {
            layout,
            title: title.clone(),
            body: body.clone(),
            ..Slide::default()
        };
        let (_, lines) = draw(&slide, Theme::Night, None, 1);
        let seen: String = lines.iter().map(|l| format!("{} ", l.text)).collect();
        assert!(seen.contains("final"), "{layout:?}: {seen}");
        if layout == Layout::Content {
            assert!(seen.contains("punto14"), "{seen}");
        }
    }
}
