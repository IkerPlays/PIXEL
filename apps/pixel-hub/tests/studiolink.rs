use pixel_hub::{App, Screen};
use pixel_ui::testing::Harness;
use pixel_ui::PixelApp;

#[test]
fn pictures_travel_between_applications() {
    let folder = std::env::temp_dir().join(format!("pixel-link-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&folder);
    let mut h = Harness::new(App::default(), 1280.0, 800.0);
    h.frame(Vec::new());
    for (from, to, id) in [
        (Screen::Draw, Screen::Photo, "pixel-photo"),
        (Screen::Photo, Screen::Slides, "pixel-slides"),
        (Screen::Slides, Screen::Notes, "pixel-notes"),
        (Screen::Vector, Screen::Draw, "pixel-draw"),
    ] {
        h.host.app.go(from, &mut h.host.shell);
        h.host.app.send_to(to, &folder, &mut h.host.shell);
        assert_eq!(h.host.app.info().id, id);
        h.frame(Vec::new());
    }
    // Every hand-over keeps its own file.
    assert_eq!(std::fs::read_dir(&folder).unwrap().count(), 4);
    std::fs::remove_dir_all(folder).unwrap();
}
