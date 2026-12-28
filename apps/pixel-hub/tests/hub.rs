use pixel_hub::{App, Screen};
use pixel_ui::testing::Harness;
use pixel_ui::PixelApp;

#[test]
fn every_application_opens_and_returns_home() {
    let mut h = Harness::new(App::default(), 1280.0, 800.0);
    assert!(h.frame(Vec::new()) > 20);
    assert_eq!(h.host.app.info().id, "pixel-hub");
    assert!(h.host.app.panels().is_empty());

    for (screen, id) in [
        (Screen::Draw, "pixel-draw"),
        (Screen::Video, "pixel-video"),
        (Screen::Motion, "pixel-motion"),
        (Screen::Model, "pixel-3d"),
        (Screen::Audio, "pixel-audio"),
        (Screen::Assets, "pixel-assets"),
        (Screen::Vector, "pixel-vector"),
    ] {
        h.host.app.go(screen, &mut h.host.shell);
        for _ in 0..3 {
            assert!(h.frame(Vec::new()) > 10);
        }
        assert_eq!(h.host.app.info().id, id);
        assert!(!h.host.app.panels().is_empty());
    }

    h.host.app.go(Screen::Home, &mut h.host.shell);
    h.frame(Vec::new());
    assert_eq!(h.host.app.info().id, "pixel-hub");
}

#[test]
fn tabs_and_search_lay_out() {
    for (width, height) in [(1280.0, 800.0), (800.0, 600.0), (390.0, 780.0)] {
        let mut h = Harness::new(App::default(), width, height);
        for tab in [
            pixel_hub::Tab::Apps,
            pixel_hub::Tab::Files,
            pixel_hub::Tab::Home,
        ] {
            h.host.app.home.tab = tab;
            assert!(h.frame(Vec::new()) > 10);
        }
        h.host.app.home.search = "video".into();
        assert!(h.frame(Vec::new()) > 10);
    }
}

#[test]
fn narrow_home_lays_out() {
    let mut h = Harness::new(App::default(), 390.0, 780.0);
    for _ in 0..3 {
        assert!(h.frame(Vec::new()) > 10);
    }
}
