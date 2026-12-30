use pixel_notes::markdown::{self, Block, Marker};
use pixel_notes::{edit, App};
use pixel_ui::testing::Harness;
use pixel_ui::PixelApp;

#[test]
fn formatting_wraps_prefixes_and_undoes_itself() {
    let mut text = "one two".to_owned();
    let selection = edit::wrap(&mut text, 4..7, "**");
    assert_eq!(text, "one **two**");
    edit::wrap(&mut text, selection, "**");
    assert_eq!(text, "one two");
    let mut text = "a\nb".to_owned();
    edit::prefix(&mut text, 0..3, "- ");
    assert_eq!(text, "- a\n- b");
    edit::prefix(&mut text, 0..7, "- ");
    assert_eq!(text, "a\nb");
}

#[test]
fn hashtags_are_found_outside_headings_and_code() {
    let note = pixel_notes::doc::Note {
        body: "# Title #Work\n`#no` and #año, #12 #work.\n```\n#hidden\n```".into(),
    };
    assert_eq!(note.tags(), ["año", "work"]);
}

#[test]
fn double_brackets_link_to_notes() {
    let blocks = markdown::parse("see [[Shopping]] and `[[code]]` [[ ]]");
    let Block::Paragraph { spans, .. } = &blocks[0] else {
        panic!("{blocks:?}");
    };
    let links: Vec<&str> = spans.iter().filter_map(|s| s.link.as_deref()).collect();
    assert_eq!(links, ["note:Shopping"]);
    let text: String = spans.iter().map(|s| s.text.as_str()).collect();
    assert_eq!(text, "see Shopping and [[code]] [[ ]]");

    let mut app = App::default();
    app.new_note("# Home".into());
    app.follow("Shopping");
    assert_eq!(app.note().title(), "Shopping");
    app.follow("home");
    assert_eq!(app.note().title(), "Home");
}

#[test]
fn tasks_can_be_ticked_from_the_preview() {
    let mut text = "# T\n\n- [ ] milk\n- [x] bread".to_owned();
    let tasks: Vec<(bool, usize)> = markdown::parse(&text)
        .into_iter()
        .filter_map(|b| match b {
            Block::Item {
                marker: Marker::Task(done, at),
                ..
            } => Some((done, at)),
            _ => None,
        })
        .collect();
    assert_eq!((tasks[0].0, tasks[1].0), (false, true));
    edit::toggle_task(&mut text, tasks[0].1);
    assert!(text.contains("- [x] milk"));
}

#[test]
fn notebooks_keep_attachments_and_export_safe_pages() {
    let dir = std::env::temp_dir().join(format!("pixel-notes-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let png = dir.join("my cat.png");
    let image = pixel_renderer::Raster::filled(8, 8, [1, 2, 3, 255]);
    pixel_media::images::save_png(&image, &png).unwrap();

    let mut app = App::default();
    app.new_note("# Cats\n\n<script>x()</script>\n\n[go](javascript:x())".into());
    assert_eq!(app.attach(&png).unwrap(), "my-cat.png");
    assert_eq!(app.attach(&png).unwrap(), "my-cat.png");
    app.save_project(&dir.join("book")).unwrap();

    let mut back = App::default();
    back.open_project(&dir.join("book.pixel")).unwrap();
    assert_eq!(back.book, app.book);
    assert!(!back.unsaved());
    let page = markdown::page(&back.book, "Cats", &back.note().body);
    assert!(page.contains("data:image/png;base64,iVBOR"));
    assert!(!page.contains("<script>") && !page.contains("href=\"javascript"));
    std::fs::remove_dir_all(dir).unwrap();
}

#[test]
fn every_mode_lays_out_wide_and_narrow() {
    for width in [1280.0, 420.0] {
        let mut app = App::default();
        app.new_note("# A\n\n> q\n\n|a|b|\n|-|-|\n|1|2|\n\n```\nc\n```\n\n---\n1. x".into());
        let mut h = Harness::new(app, width, 800.0);
        for mode in [
            pixel_notes::Mode::Write,
            pixel_notes::Mode::Split,
            pixel_notes::Mode::Read,
        ] {
            h.host.app.mode = mode;
            assert!(h.frame(Vec::new()) > 10);
        }
        assert!(h.host.app.status().contains("1 / 1"));
    }
}

#[test]
fn notes_know_who_links_to_them() {
    let mut app = App::default();
    app.new_note("# Plan\n".into());
    app.new_note("see [[plan]] later".into());
    let from = app.current;
    app.follow("Plan");
    assert_eq!(app.backlinks(), vec![from]);
    app.open_note(from);
    assert!(app.backlinks().is_empty());
}
