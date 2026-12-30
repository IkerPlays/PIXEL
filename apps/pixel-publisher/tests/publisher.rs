use pixel_publisher::layout::{flow, template, Content, Frame};
use pixel_publisher::App;
use pixel_ui::testing::Harness;

#[test]
fn text_runs_into_the_next_frame_and_reports_what_is_left() {
    let mut book = template("Book");
    let story = "word ".repeat(600);
    if let Content::Text { text, .. } = &mut book.pages[0].frames[1].content {
        *text = story.clone();
    }
    let result = flow(&book);
    let first = &result.lines[&(0, 1)];
    let second = &result.lines[&(1, 0)];
    assert!(!first.is_empty() && !second.is_empty());
    let shown: usize = first
        .iter()
        .chain(second)
        .map(|l| l.text.split_whitespace().count())
        .sum();
    assert_eq!(shown, 600);
    assert!(result.overflow.is_empty());
    // Without the second frame the rest has nowhere to go.
    book.pages.pop();
    assert_eq!(flow(&book).overflow, [(0, 1)]);
}

#[test]
fn columns_sit_side_by_side() {
    let mut magazine = template("Magazine");
    if let Content::Text { text, .. } = &mut magazine.pages[0].frames[2].content {
        *text = "word ".repeat(400);
    }
    let lines = &flow(&magazine).lines[&(0, 2)];
    let mut lefts: Vec<i32> = lines.iter().map(|l| l.x as i32).collect();
    lefts.sort_unstable();
    lefts.dedup();
    assert!(lefts.len() > 1, "{lefts:?}");
}

#[test]
fn pages_are_drawn_edited_saved_and_exported() {
    let mut app = App::default();
    app.add(Frame::text([0.0; 4], "Hi", 20.0).content);
    app.add(Content::Box);
    app.raise(false);
    assert_eq!(app.selected, Some(0));
    app.commit();
    app.remove();
    app.undo();
    assert_eq!(app.publication.pages[0].frames.len(), 2);
    app.add_page();
    let page = app.render(0, 1.0);
    assert_eq!((page.width, page.height), (595, 842));
    assert!(app.export_pdf().unwrap().starts_with(b"%PDF"));

    let dir = std::env::temp_dir().join(format!("pixel-publisher-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let png = dir.join("p.png");
    pixel_media::images::save_png(&page, &png).unwrap();
    app.add_picture(&png).unwrap();
    app.save_project(&dir.join("m")).unwrap();
    let mut back = App::default();
    back.open_project(&dir.join("m.pixel")).unwrap();
    assert_eq!(back.publication, app.publication);
    assert_eq!(back.pictures, app.pictures);
    std::fs::remove_dir_all(dir).unwrap();
    for width in [1280.0, 420.0] {
        let mut h = Harness::new(App::default(), width, 800.0);
        assert!(h.frame(Vec::new()) > 5);
    }
}

#[test]
fn pages_are_duplicated_and_reordered() {
    let mut app = App::default();
    let total = app.publication.pages.len();
    let first = app.publication.pages[0].clone();
    app.go(0);
    app.duplicate_page();
    assert_eq!((app.publication.pages.len(), app.page), (total + 1, 1));
    assert_eq!(app.publication.pages[1], first);
    app.go(0);
    app.add_page();
    let new = app.publication.pages[1].clone();
    app.move_page(false);
    assert_eq!(app.page, 0);
    assert_eq!(app.publication.pages[0], new);
    app.move_page(false);
    assert_eq!(app.page, 0);
    app.go(usize::MAX);
    app.move_page(true);
    assert_eq!(app.page + 1, app.publication.pages.len());
}

#[test]
fn carried_text_flows_at_the_width_of_the_next_frame() {
    let mut book = template("Book");
    let mut narrow = Frame::text([40.0, 40.0, 80.0, 40.0], "", 10.0);
    let mut wide = Frame::text([40.0, 100.0, 300.0, 400.0], "", 10.0);
    if let Content::Text { text, .. } = &mut narrow.content {
        *text = "one two three four five six seven eight nine ten eleven twelve \
                 thirteen fourteen fifteen sixteen seventeen\nlast"
            .into();
    }
    if let Content::Text { continues, .. } = &mut wide.content {
        *continues = true;
    }
    book.pages.truncate(1);
    book.pages[0].frames = vec![narrow, wide];
    let result = flow(&book);
    let rest = &result.lines[&(0, 1)];
    // The rest of the first paragraph on one wide line, then the second one.
    assert_eq!(rest.len(), 2, "{rest:?}");
    assert!(rest[0].text.ends_with("seventeen"));
    assert_eq!(rest[1].text, "last");
}
