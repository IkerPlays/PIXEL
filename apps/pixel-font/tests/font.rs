use ab_glyph::{Font as _, FontRef};
use pixel_font::font::{oriented, Font, Glyph, Point};
use pixel_font::{specimen, truetype, App};
use pixel_ui::testing::Harness;

fn square(a: i16, b: i16) -> Vec<Point> {
    [(a, a), (b, a), (b, b), (a, b)]
        .map(|(x, y)| Point { x, y, on: true })
        .to_vec()
}

fn ring() -> Font {
    let mut font = Font::default();
    font.glyphs.insert(
        'o',
        Glyph {
            width: 700,
            contours: vec![square(0, 600), square(200, 400)],
        },
    );
    font
}

fn dark(font: &Font, x: usize, y: usize) -> bool {
    specimen(font, "o", 100.0).pixel(x, y)[0] < 128
}

#[test]
fn the_exported_file_is_a_readable_font_with_holes() {
    let font = ring();
    let data = truetype::write(&font);
    let face = FontRef::try_from_slice(&data).unwrap();
    assert_eq!(face.units_per_em(), Some(1000.0));
    let id = face.glyph_id('o');
    assert!(id.0 > 0 && face.glyph_id('z').0 == 0);
    assert_eq!(face.h_advance_unscaled(id), 700.0);
    assert!(face.outline(id).is_some());
    // Both squares were drawn the same way, yet the inner one is a hole.
    let turned = oriented(&font.glyphs[&'o'].contours);
    assert_eq!(turned.len(), 2);
    assert!(dark(&font, 20, 65), "the ring is inked");
    assert!(!dark(&font, 46, 65), "its middle is not");
}

/// Sizes the format fixes; readers stricter than ours reject anything else.
#[test]
fn kerning_pairs_reach_the_exported_file() {
    let mut font = ring();
    let letter = *font.glyphs.keys().find(|c| **c != ' ').unwrap();
    font.set_kern(letter, letter, -120);
    font.set_kern(letter, '?', 50);
    let data = truetype::write(&font);
    let face = FontRef::try_from_slice(&data).unwrap();
    let id = face.glyph_id(letter);
    assert_eq!(face.kern_unscaled(id, id), -120.0);
    assert_eq!(face.kern_unscaled(id, face.glyph_id(' ')), 0.0);
    font.set_kern(letter, letter, 0);
    assert_eq!(font.kern(letter, letter), 0);
    assert!(font.valid());
}

#[test]
fn tables_have_their_fixed_sizes() {
    let data = truetype::write(&ring());
    let count = usize::from(u16::from_be_bytes([data[4], data[5]]));
    for entry in data[12..12 + 16 * count].chunks(16) {
        let length = u32::from_be_bytes(entry[12..16].try_into().unwrap());
        let expected = match &entry[..4] {
            b"head" => 54,
            b"hhea" => 36,
            b"maxp" => 32,
            b"OS/2" => 96,
            b"post" => 32,
            _ => continue,
        };
        assert_eq!(length, expected, "{}", String::from_utf8_lossy(&entry[..4]));
    }
}

#[test]
fn a_font_can_be_imported_from_what_was_exported() {
    let data = truetype::write(&ring());
    let mut back = Font::default();
    assert_eq!(back.import(&data, "o?").unwrap(), 1);
    let glyph = &back.glyphs[&'o'];
    assert_eq!((glyph.width, glyph.contours.len()), (700, 2));
    assert!(back.import(b"nonsense", "o").is_err());
}

#[test]
fn drawing_undo_projects_and_layout() {
    let mut app = App::default();
    app.add_point(0, 0);
    app.add_point(500, 0);
    app.finish();
    assert!(app.glyph().unwrap().contours.is_empty());
    for (x, y) in [(0, 0), (500, 0), (250, 700)] {
        app.add_point(x, y);
    }
    app.finish();
    app.commit();
    app.toggle_curve();
    assert!(!app.glyph().unwrap().contours[0][2].on);
    app.commit();
    app.undo();
    assert!(app.glyph().unwrap().contours[0][2].on);
    let dir = std::env::temp_dir().join(format!("pixel-font-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    app.save_project(&dir.join("f")).unwrap();
    let mut back = App::default();
    back.open_project(&dir.join("f.pixel")).unwrap();
    assert_eq!(back.font, app.font);
    std::fs::remove_dir_all(dir).unwrap();
    for width in [1280.0, 420.0] {
        let mut h = Harness::new(App::default(), width, 800.0);
        assert!(h.frame(Vec::new()) > 5);
    }
}

#[test]
fn shapes_are_copied_between_letters() {
    let mut app = App::default();
    app.select('A');
    let glyph = app.font.glyphs.entry('A').or_default();
    glyph.width = 700;
    glyph.contours = vec![vec![Point {
        x: 1,
        y: 2,
        on: true,
    }]];
    app.select('Á');
    assert!(app.copy_shapes('A'));
    assert_eq!(app.font.glyphs[&'Á'], app.font.glyphs[&'A']);
    assert!(!app.copy_shapes('Á'));
    assert!(!app.copy_shapes('Z'));
}
