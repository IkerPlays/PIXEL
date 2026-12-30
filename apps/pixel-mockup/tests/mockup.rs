use pixel_mockup::design::{html, render, Design, Kind};
use pixel_mockup::App;
use pixel_ui::testing::Harness;

#[test]
fn links_follow_screens_when_one_is_removed() {
    let mut app = App::default();
    let enter = app.design.screens[0].elements.len() - 1;
    app.trying = true;
    app.press(enter);
    assert_eq!(app.screen, 1);
    // A new first screen moves every target one further.
    for element in app.design.screens.iter_mut().flat_map(|s| &mut s.elements) {
        element.link = element.link.map(|to| to + 1);
    }
    app.design.screens.insert(0, app.design.screens[0].clone());
    app.design.remove_screen(0);
    assert_eq!(app.design, Design::default());
    app.design.remove_screen(1);
    assert_eq!(app.design.screens[0].elements[enter].link, None);
}

#[test]
fn every_component_is_drawn_and_exported() {
    let mut app = App::default();
    app.design.screens[0].elements.clear();
    let empty = render(&app.design, 0, 1.0);
    assert_eq!((empty.width, empty.height), (390, 844));
    for (kind, name) in Kind::ALL {
        app.add(kind, name);
        assert_ne!(render(&app.design, 0, 1.0).pixels, empty.pixels, "{kind:?}");
        app.remove();
    }
    app.add(Kind::Button, "<b> & \"x\"");
    app.design.screens[0].elements[0].link = Some(1);
    let page = html(&app.design, "<t>");
    assert!(page.contains("&lt;b&gt; &amp; &quot;x&quot;"));
    assert!(page.contains("<title>&lt;t&gt;</title>"));
    assert!(page.contains("href=\"#s1\""));
    assert!(!page.contains("<script"));
    app.design.screens[0].elements.clear();
    app.add(Kind::Checkbox, "Checkbox");
    app.add(Kind::Slider, "Slider");
    app.add(Kind::Progress, "Progress bar");
    app.design.screens[0].elements[2].value = 80.0;
    app.press(0);
    assert!(!app.design.screens[0].elements[0].on);
    let page = html(&app.design, "t");
    assert!(page.contains("type=\"range\" value=\"50\"") && page.contains("width:80%"));
}

#[test]
fn projects_round_trip_and_the_window_draws() {
    let dir = std::env::temp_dir().join(format!("pixel-mockup-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let mut app = App::default();
    app.add(Kind::Text, "hi");
    app.commit();
    app.duplicate();
    app.undo();
    app.save_project(&dir.join("d")).unwrap();
    let mut back = App::default();
    back.open_project(&dir.join("d.pixel")).unwrap();
    assert_eq!(back.design, app.design);
    assert_eq!(back.design.screens[0].elements.len(), 6);
    std::fs::remove_dir_all(dir).unwrap();
    for width in [1280.0, 420.0] {
        let mut h = Harness::new(App::default(), width, 800.0);
        assert!(h.frame(Vec::new()) > 5);
    }
}

#[test]
fn components_are_restacked_and_centred() {
    let mut app = App::default();
    app.design.screens[0].elements.clear();
    app.add(Kind::Box, "a");
    app.add(Kind::Button, "b");
    app.restack(true);
    assert_eq!(app.selected, Some(1));
    app.restack(false);
    assert_eq!(app.selected, Some(0));
    assert_eq!(app.design.screens[0].elements[0].kind, Kind::Button);
    app.restack(false);
    assert_eq!(app.selected, Some(0));
    app.design.screens[0].elements[0].area[0] = 0.0;
    app.centre();
    let element = &app.design.screens[0].elements[0];
    assert_eq!(element.area[0] * 2.0 + element.area[2], 390.0);
}
