use pixel_live::App;
use pixel_media::capture::Video;
use pixel_ui::testing::Harness;
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

#[test]
fn the_key_is_never_saved() {
    let dir = std::env::temp_dir().join(format!("pixel-live-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let mut app = App::default();
    app.setup.server = "rtmp://example.invalid/live".into();
    app.key = "SECRET-KEY-123".into();
    app.save_project(&dir.join("s")).unwrap();
    let project = pixel_project::Project::load(&dir.join("s.pixel")).unwrap();
    for data in project.entries.values() {
        assert!(!String::from_utf8_lossy(data).contains("SECRET"));
    }
    let mut back = App::default();
    back.open_project(&dir.join("s.pixel")).unwrap();
    assert_eq!(back.setup, app.setup);
    assert!(back.key.is_empty());
    back.setup.server = "http://no".into();
    assert!(back.go_live().is_err());
    std::fs::remove_dir_all(dir).unwrap();
    for width in [1280.0, 420.0] {
        let mut h = Harness::new(App::default(), width, 800.0);
        assert!(h.frame(Vec::new()) > 5);
    }
}

/// Streams to an RTMP server on this computer and checks what arrives.
#[test]
fn a_stream_reaches_a_server() {
    if !cfg!(target_os = "linux") || !pixel_media::ffmpeg::available() {
        return;
    }
    let file = std::env::temp_dir().join(format!("pixel-rtmp-{}.flv", std::process::id()));
    let port = 20000 + std::process::id() % 20000;
    let url = format!("rtmp://127.0.0.1:{port}/live");
    let mut server = Command::new("ffmpeg")
        .args(["-v", "error", "-y", "-listen", "1", "-i"])
        .arg(format!("{url}/test-key"))
        .args(["-c", "copy"])
        .arg(&file)
        .stdin(Stdio::null())
        .spawn()
        .unwrap();
    std::thread::sleep(Duration::from_secs(1));
    let mut app = App::default();
    app.setup.server = url;
    app.key = "test-key".into();
    let s = app.setup.scenes.current_mut();
    s.video = Video::Test;
    s.audio = "tone".into();
    s.height = 240;
    app.go_live().unwrap();
    std::thread::sleep(Duration::from_secs(4));
    // The session ends FFmpeg properly when dropped.
    app.monitor.session = None;
    let started = Instant::now();
    while server.try_wait().unwrap().is_none() {
        if started.elapsed() > Duration::from_secs(15) {
            let _ = server.kill();
            break;
        }
        std::thread::sleep(Duration::from_millis(100));
    }
    let probe = pixel_media::ffmpeg::probe(&file).unwrap();
    let _ = std::fs::remove_file(&file);
    assert_eq!(probe.height, 240);
    assert!(probe.duration > 1.0, "{}", probe.duration);
}
