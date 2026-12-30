use pixel_subtitles::cues::{self, parse, parse_time, Cue};
use pixel_subtitles::App;
use pixel_ui::testing::Harness;

#[test]
fn both_formats_read_and_write() {
    let srt = "\u{feff}1\r\n00:00:01,500 --> 00:00:03,000\r\nHello\r\nthere\r\n\r\n2\n00:01:00,000 --> 00:01:02,250\nBye\n";
    let found = parse(srt);
    assert_eq!(found.len(), 2);
    assert_eq!((found[0].start, found[0].end), (1500, 3000));
    assert_eq!(found[0].text, "Hello\nthere");
    assert_eq!(parse(&cues::srt(&found)), found);
    assert_eq!(parse(&cues::vtt(&found)), found);
    let vtt = "WEBVTT\n\nNOTE x\n\n01:05.2 --> 01:07.000 line:0\nTop\n";
    assert_eq!(parse(vtt)[0].start, 65_200);
    assert_eq!(parse_time("1:00:00"), Some(3_600_000));
    for bad in ["", "a", "1:2:3:4", "00:00,1234", "-1"] {
        assert_eq!(parse_time(bad), None, "{bad}");
    }
}

fn cue(start: u64, end: u64, text: &str) -> Cue {
    Cue {
        start,
        end,
        text: text.into(),
    }
}

#[test]
fn waveform_window_is_always_full() {
    let peaks = vec![0.5; 300];
    let seen = pixel_subtitles::window(&peaks, 2000);
    assert_eq!(seen.len(), 1200);
    assert_eq!((seen[0], seen[99], seen[100]), (0.5, 0.5, 0.0));
}

#[test]
fn problems_are_found() {
    let list = [
        cue(0, 2000, "fine"),
        cue(2000, 1000, "x"),
        cue(3000, 6000, "overlaps"),
        cue(4000, 4200, "far too much to read in this short moment"),
    ];
    assert_eq!(cues::problem(&list, 0), None);
    assert_eq!(cues::problem(&list, 1), Some("Ends before it starts"));
    assert_eq!(cues::problem(&list, 2), Some("Overlaps the next one"));
    assert_eq!(cues::problem(&list, 3), Some("Too fast to read"));
}

#[test]
fn timing_editing_undo_and_projects() {
    let mut app = App::default();
    app.time = 5000;
    app.add();
    app.commit();
    app.time = 4000;
    app.mark(true);
    assert_eq!((app.cues[0].start, app.cues[0].end), (4000, 7000));
    app.commit();
    app.shift(-10_000);
    assert_eq!(app.cues[0].start, 0);
    app.undo();
    assert_eq!(app.cues[0].start, 4000);
    let dir = std::env::temp_dir().join(format!("pixel-subtitles-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    app.save_project(&dir.join("s")).unwrap();
    let mut back = App::default();
    back.open_project(&dir.join("s.pixel")).unwrap();
    assert_eq!(back.cues, app.cues);
    std::fs::remove_dir_all(dir).unwrap();
    for width in [1280.0, 420.0] {
        let mut app = App::default();
        app.add();
        app.cues[0].text = "Hi".into();
        let mut h = Harness::new(app, width, 800.0);
        assert!(h.frame(Vec::new()) > 5);
    }
}

#[test]
fn a_video_gets_a_subtitle_track() {
    if !pixel_media::ffmpeg::available() {
        return;
    }
    let dir = std::env::temp_dir().join(format!("pixel-subtitled-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let video = dir.join("in.mp4");
    let mut args: Vec<std::ffi::OsString> =
        ["-f", "lavfi", "-i", "testsrc2=size=64x64:rate=5", "-t", "1"]
            .map(Into::into)
            .to_vec();
    args.push(video.clone().into());
    pixel_media::ffmpeg::run_job(&args).unwrap();
    let mut app = App::default();
    assert!(app.add_to_video(&dir.join("out.mp4")).is_err());
    app.open_media(&video).unwrap();
    app.add();
    app.cues[0].text = "Hello".into();
    assert!(app.add_to_video(&video).is_err());
    for name in ["out.mp4", "out.mkv"] {
        let job = app.add_to_video(&dir.join(name)).unwrap();
        let path = loop {
            if let Some(done) = job.poll() {
                break done.unwrap().unwrap();
            }
            std::thread::sleep(std::time::Duration::from_millis(20));
        };
        let back = dir.join("back.srt");
        let args = [
            "-i".into(),
            path.into(),
            "-map".into(),
            "0:s".into(),
            back.clone().into(),
        ];
        pixel_media::ffmpeg::run_job(&args).unwrap();
        assert!(std::fs::read_to_string(&back).unwrap().contains("Hello"));
    }
    std::fs::remove_dir_all(dir).unwrap();
}

#[test]
fn old_encodings_keep_their_letters() {
    use pixel_core::decode_text as decode;
    use pixel_subtitles::cues::parse;
    let latin = b"1\r\n00:00:01,000 --> 00:00:02,000\r\n\xbfQu\xe9 ni\xf1o? \x93S\xed\x94\r\n   \r\n2\r\n00:00:03,000 --> 00:00:04,000\r\nAdi\xf3s\r\n";
    let cues = parse(&decode(latin));
    assert_eq!(cues.len(), 2, "{cues:?}");
    assert_eq!(cues[0].text, "¿Qué niño? “Sí”");
    assert_eq!(cues[1].text, "Adiós");
    let wide: Vec<u8> = [0xff, 0xfe]
        .into_iter()
        .chain("eñe".encode_utf16().flat_map(u16::to_le_bytes))
        .collect();
    assert_eq!(decode(&wide), "eñe");
    assert_eq!(decode("ñandú".as_bytes()), "ñandú");
}
