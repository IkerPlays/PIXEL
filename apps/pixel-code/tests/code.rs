use pixel_code::edit::{indent_after, line_start, matches};
use pixel_code::syntax::{highlight, outline, Language, Token};
use pixel_code::App;
use pixel_ui::testing::Harness;

fn words(source: &str, language: Language, token: Token) -> Vec<&str> {
    highlight(source, language)
        .into_iter()
        .filter(|(_, t)| *t == token)
        .map(|(r, _)| &source[r])
        .collect()
}

#[test]
fn colors_follow_the_language() {
    let rust = "fn a<'x>() { let s = \"// no\\\" comment\"; } // yes 12";
    assert_eq!(words(rust, Language::Rust, Token::Keyword), ["fn", "let"]);
    assert_eq!(
        words(rust, Language::Rust, Token::Text),
        ["\"// no\\\" comment\""]
    );
    assert_eq!(words(rust, Language::Rust, Token::Comment), ["// yes 12"]);
    assert_eq!(
        words("x = 3.5 # y", Language::Python, Token::Number),
        ["3.5"]
    );
    let html = "<p class=\"a\">don't</p><!-- c -->";
    assert_eq!(
        words(html, Language::Markup, Token::Tag),
        ["<p", ">", "</p", ">"]
    );
    assert_eq!(words(html, Language::Markup, Token::Text), ["\"a\""]);
    // An open quote or comment never runs past the end.
    for source in ["\"ñ", "/* ñ", "'", "`é", "<"] {
        for language in [Language::Script, Language::Markup, Language::Markdown] {
            highlight(source, language);
        }
    }
    assert_eq!(
        outline("pub fn one() {\n  x\n}\nasync fn two() {", Language::Rust),
        [(0, "fn one()".to_owned()), (3, "fn two()".to_owned())]
    );
}

#[test]
fn text_operations() {
    assert_eq!(line_start("añ\nb\nc", 2), 5);
    assert_eq!(matches("aaaa", "aa"), [0, 2]);
    assert_eq!(
        indent_after("  a {", "  a {\n", 6).as_deref(),
        Some("      ")
    );
    assert_eq!(indent_after("ab", "a\nb", 2), None);
    // Pasting is not typing a new line.
    assert_eq!(indent_after("  a", "  a\nx", 4), None);
}

#[test]
fn files_keep_their_line_ends_and_projects_round_trip() {
    let dir = std::env::temp_dir().join(format!("pixel-code-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join("a.py");
    std::fs::write(&path, "one = 1\r\ntwo = 1\r\n").unwrap();
    let mut app = App::default();
    app.open_file(&path).unwrap();
    app.open_file(&path).unwrap();
    assert_eq!(app.files.len(), 2);
    app.query = "1".into();
    app.replacement = "2".into();
    assert_eq!(app.replace_all(), 2);
    assert!(app.unsaved());
    app.files[1].write(&path).unwrap();
    assert_eq!(std::fs::read(&path).unwrap(), b"one = 2\r\ntwo = 2\r\n");
    app.save_project(&dir.join("w")).unwrap();
    let mut back = App::default();
    back.open_project(&dir.join("w.pixel")).unwrap();
    assert_eq!(back.files.len(), 2);
    assert_eq!(back.files[1].text, "one = 2\ntwo = 2\n");
    assert!(back.files[1].path.is_none());
    std::fs::write(&path, [0xff, 0xfe]).unwrap();
    assert!(App::default().open_file(&path).is_err());
    std::fs::remove_dir_all(dir).unwrap();
    for width in [1280.0, 420.0] {
        let mut h = Harness::new(App::default(), width, 800.0);
        assert!(h.frame(Vec::new()) > 5);
    }
}

#[test]
fn typing_in_the_editor_indents_the_new_line() {
    let mut h = Harness::new(App::default(), 1280.0, 800.0);
    h.host.app.files[0].text.clear();
    h.frame(Vec::new());
    let at = egui::pos2(300.0, 200.0);
    let button = |pressed| egui::Event::PointerButton {
        pos: at,
        button: egui::PointerButton::Primary,
        pressed,
        modifiers: egui::Modifiers::NONE,
    };
    h.frame(vec![egui::Event::PointerMoved(at)]);
    h.frame(vec![button(true)]);
    h.frame(vec![button(false)]);
    h.frame(vec![egui::Event::Text("if x {".into())]);
    h.frame(vec![egui::Event::Key {
        key: egui::Key::Enter,
        physical_key: None,
        pressed: true,
        repeat: false,
        modifiers: egui::Modifiers::NONE,
    }]);
    h.frame(vec![egui::Event::Text("y".into())]);
    assert_eq!(h.host.app.files[0].text, "if x {\n    y");
    assert!(h.host.app.unsaved());
}

#[test]
fn comments_toggle_over_the_selected_lines() {
    use pixel_code::edit::toggle_comment;
    let code = "a\n  b\n\nc";
    let commented = toggle_comment(code, 0, 5, "//");
    assert_eq!(commented, "// a\n  // b\n\nc");
    assert_eq!(toggle_comment(&commented, 9, 0, "//"), code);
    // The shortcut reaches the open file.
    let mut h = Harness::new(App::default(), 1280.0, 800.0);
    h.host.app.files[0].text = "x".into();
    h.frame(Vec::new());
    let at = egui::pos2(300.0, 200.0);
    let button = |pressed| egui::Event::PointerButton {
        pos: at,
        button: egui::PointerButton::Primary,
        pressed,
        modifiers: egui::Modifiers::NONE,
    };
    h.frame(vec![egui::Event::PointerMoved(at)]);
    h.frame(vec![button(true)]);
    h.frame(vec![button(false)]);
    h.frame(vec![egui::Event::Key {
        key: egui::Key::Slash,
        physical_key: None,
        pressed: true,
        repeat: false,
        modifiers: egui::Modifiers::COMMAND,
    }]);
    assert_eq!(h.host.app.files[0].text, "// x");
    // Saving works with the cursor in the editor.
    let path = std::env::temp_dir().join(format!("pixel-code-save-{}.rs", std::process::id()));
    h.host.app.files[0].path = Some(path.clone());
    h.frame(vec![egui::Event::Key {
        key: egui::Key::S,
        physical_key: None,
        pressed: true,
        repeat: false,
        modifiers: egui::Modifiers::COMMAND,
    }]);
    assert_eq!(std::fs::read_to_string(&path).unwrap(), "// x");
    std::fs::remove_file(path).unwrap();
}

#[test]
fn words_are_completed_and_lines_duplicated() {
    use pixel_code::edit::{completion, duplicate_line};
    let text = "value values value va";
    assert_eq!(completion(text, text.len()).as_deref(), Some("lue"));
    // Equally used: the nearest wins.
    assert_eq!(completion("año añadir añ", 13).as_deref(), Some("adir"));
    for (text, at) in [("abc", 1), ("abc ", 4), ("zz a", 4)] {
        assert_eq!(completion(text, at), None, "{text}");
    }
    assert_eq!(
        duplicate_line("a\nbc\nd", 3),
        ("a\nbc\nbc\nd".to_owned(), 6)
    );
    assert_eq!(duplicate_line("", 0), ("\n".to_owned(), 1));
}

#[test]
fn lines_move_up_and_down() {
    use pixel_code::edit::move_line;
    let text = "one\ntwo\nthree\n";
    assert_eq!(
        move_line(text, 1, true),
        Some(("two\none\nthree\n".into(), 5))
    );
    assert_eq!(
        move_line(text, 5, false),
        Some(("two\none\nthree\n".into(), 1))
    );
    assert_eq!(move_line(text, 0, false), None);
    // The last line does not move past the final line break.
    assert_eq!(move_line(text, 9, true), None);
    assert_eq!(move_line(text, text.len(), false), None);
    assert_eq!(move_line("a\nb", 0, true), Some(("b\na".into(), 2)));
}
