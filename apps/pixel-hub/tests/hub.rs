use pixel_hub::App;
use pixel_ui::testing::Harness;
use pixel_ui::PixelApp;

#[test]
fn home_opens_draw_and_returns() {
    let mut h = Harness::new(App::default(), 1280.0, 800.0);
    h.frame(Vec::new());
    assert_eq!(h.host.app.info().id, "pixel-hub");
    assert!(h.host.app.panels().is_empty());

    h.host.app.open_draw(&mut h.host.shell);
    assert!(h.frame(Vec::new()) > 20);
    assert_eq!(h.host.app.info().id, "pixel-draw");
    assert!(!h.host.app.panels().is_empty());

    h.host.app.home(&mut h.host.shell);
    h.frame(Vec::new());
    assert_eq!(h.host.app.info().id, "pixel-hub");
}
