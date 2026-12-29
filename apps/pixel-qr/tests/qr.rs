use pixel_qr::code::{read, Code, Kind};
use pixel_qr::App;
use pixel_ui::testing::Harness;

fn code(kind: Kind, fields: [&str; 3]) -> Code {
    Code {
        kind,
        fields: fields.map(String::from),
        ..Code::default()
    }
}

#[test]
fn what_is_drawn_can_be_read_back() {
    for dots in [false, true] {
        let mut made = code(Kind::Text, ["héllo ✓ 123", "", ""]);
        made.dots = dots;
        made.dark = [40, 20, 120];
        assert_eq!(read(&made.picture().unwrap()), ["héllo ✓ 123"], "{dots}");
    }
}

#[test]
fn payloads_follow_the_usual_formats() {
    let wifi = code(Kind::Wifi, ["my;net", "p:ss", ""]);
    assert_eq!(wifi.payload().unwrap(), "WIFI:T:WPA;S:my\\;net;P:p\\:ss;;");
    let link = code(Kind::Link, ["example.com", "", ""]);
    assert_eq!(link.payload().unwrap(), "https://example.com");
    let mail = code(Kind::Email, ["a@b.es", "Hi there", ""]);
    assert_eq!(
        mail.payload().unwrap(),
        "mailto:a@b.es?subject=Hi%20there&body="
    );
    let contact = code(Kind::Contact, ["A\nTEL:1", "2", ""]);
    assert!(contact.payload().unwrap().contains("FN:A TEL:1\n"));
    assert_eq!(code(Kind::Text, ["", "", ""]).payload(), None);
    assert!(code(Kind::Text, [&"x".repeat(5000), "", ""])
        .picture()
        .is_err());
}

#[test]
fn projects_round_trip_and_lay_out() {
    let dir = std::env::temp_dir().join(format!("pixel-qr-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    for width in [1280.0, 420.0] {
        let mut h = Harness::new(App::default(), width, 800.0);
        assert!(h.frame(Vec::new()) > 5);
        h.host.app.code = code(Kind::Phone, ["600", "", ""]);
        assert!(h.frame(Vec::new()) > 5);
    }
    let mut app = App::default();
    app.code = code(Kind::Phone, ["600", "", ""]);
    app.save_project(&dir.join("a")).unwrap();
    let mut back = App::default();
    back.open_project(&dir.join("a.pixel")).unwrap();
    assert_eq!(back.code, app.code);
    assert!(app.code.svg().unwrap().contains("<rect"));
    std::fs::remove_dir_all(dir).unwrap();
}
