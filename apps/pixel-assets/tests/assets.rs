use pixel_assets::{App, Filter};
use pixel_media::MediaKind;
use pixel_ui::testing::Harness;
use pixel_ui::PixelApp;

#[test]
fn import_browse_and_filter() {
    let dir = std::env::temp_dir().join(format!("pixel-assets-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let image = pixel_renderer::Raster::filled(32, 16, [200, 40, 40, 255]);
    pixel_media::images::save_png(&image, &dir.join("red.png")).unwrap();

    let mut h = Harness::new(App::at(dir.join("library")), 1280.0, 800.0);
    assert!(h.frame(Vec::new()) > 10);
    h.host
        .app
        .file_dropped(dir.join("red.png"), &mut h.host.shell);
    for _ in 0..100 {
        assert!(h.frame(Vec::new()) > 10);
        std::thread::sleep(std::time::Duration::from_millis(5));
    }
    assert_eq!(h.host.app.visible().len(), 1);
    h.host.app.filter = Filter::Kind(MediaKind::Audio);
    assert!(h.host.app.visible().is_empty());
    h.host.app.filter = Filter::All;
    h.host.app.query = "RED".into();
    assert_eq!(h.host.app.visible().len(), 1);
    std::fs::remove_dir_all(dir).unwrap();
}

#[test]
fn repeated_files_are_found_by_content() {
    let dir = std::env::temp_dir().join(format!("pixel-assets-dup-{}", std::process::id()));
    let library = dir.join("library");
    std::fs::create_dir_all(library.join("sub")).unwrap();
    std::fs::write(library.join("a.bin"), b"same").unwrap();
    std::fs::write(library.join("sub/b.bin"), b"same").unwrap();
    std::fs::write(library.join("c.bin"), b"diff").unwrap();
    std::fs::write(library.join("d.bin"), b"longer").unwrap();
    let mut h = Harness::new(App::at(library), 1280.0, 800.0);
    h.host.app.find_duplicates();
    for _ in 0..200 {
        h.frame(Vec::new());
        if !h.host.app.searching() {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(5));
    }
    let names: Vec<String> = h.host.app.visible().into_iter().map(|i| i.name).collect();
    assert_eq!(names, ["a.bin", "b.bin"]);
    std::fs::remove_dir_all(dir).unwrap();
}

#[test]
fn sorting_keeps_folders_first() {
    let dir = std::env::temp_dir().join(format!("pixel-assets-sort-{}", std::process::id()));
    let library = dir.join("library");
    std::fs::create_dir_all(library.join("zz")).unwrap();
    std::fs::write(library.join("a.wav"), [0; 2]).unwrap();
    std::fs::write(library.join("b.png"), [0; 9]).unwrap();
    let mut app = App::at(library);
    let names = |app: &App| {
        let items = app.visible();
        items.into_iter().map(|i| i.name).collect::<Vec<_>>()
    };
    assert_eq!(names(&app), ["zz", "a.wav", "b.png"]);
    app.sort = pixel_assets::Sort::Size;
    assert_eq!(names(&app), ["zz", "b.png", "a.wav"]);
    app.sort = pixel_assets::Sort::Type;
    assert_eq!(names(&app), ["zz", "b.png", "a.wav"]);
    std::fs::remove_dir_all(dir).unwrap();
}
