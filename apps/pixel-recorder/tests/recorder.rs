use pixel_media::capture::Video;
use pixel_recorder::{clock, App};
use pixel_ui::testing::Harness;
use std::time::{Duration, Instant};

/// Skips without FFmpeg, unless the environment says it must be there.
fn ffmpeg() -> bool {
    let found = pixel_media::ffmpeg::available();
    assert!(found || std::env::var_os("PIXEL_REQUIRE_FFMPEG").is_none());
    found
}

#[test]
fn scenes_are_saved_and_the_window_draws() {
    assert_eq!(clock(3723.9), "01:02:03");
    let dir = std::env::temp_dir().join(format!("pixel-recorder-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let mut app = App::default();
    app.scenes.current_mut().video = Video::Camera("cam".into());
    assert!(app.unsaved());
    app.save_project(&dir.join("s")).unwrap();
    let mut back = App::default();
    back.open_project(&dir.join("s.pixel")).unwrap();
    assert_eq!(back.scenes, app.scenes);
    std::fs::remove_dir_all(dir).unwrap();
    for width in [1280.0, 420.0] {
        let mut h = Harness::new(App::default(), width, 800.0);
        assert!(h.frame(Vec::new()) > 5);
    }
}

#[test]
fn a_recording_is_a_playable_video() {
    if !ffmpeg() || pixel_media::capture::System::current().is_none() {
        return;
    }
    let dir = std::env::temp_dir().join(format!("pixel-record-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let logo = dir.join("logo.png");
    let red = pixel_renderer::Raster::filled(64, 64, [200, 0, 0, 255]);
    pixel_media::images::save_png(&red, &logo).unwrap();
    let mut app = App::default();
    let s = app.scenes.current_mut();
    s.video = Video::Test;
    s.audio = "tone".into();
    s.desktop = "tone".into();
    s.desktop_volume = 40;
    s.overlay = logo.to_string_lossy().into_owned();
    s.height = 240;
    app.record(&dir.join("out")).unwrap();
    std::thread::sleep(Duration::from_secs(3));
    let session = app.monitor.session.as_mut().unwrap();
    assert!(session.stats().frames > 0, "no progress reported");
    // A small picture follows the recording, and goes away with it.
    let view = session.preview().unwrap().to_path_buf();
    assert_eq!(pixel_media::images::load(&view).unwrap().height, 360);
    session.stop();
    let started = Instant::now();
    let result = loop {
        if let Some(result) = session.poll() {
            break result;
        }
        assert!(started.elapsed() < Duration::from_secs(20), "did not stop");
        std::thread::sleep(Duration::from_millis(50));
    };
    result.unwrap();
    app.monitor.session = None;
    assert!(!view.exists());
    let probe = pixel_media::ffmpeg::probe(&dir.join("out.mkv")).unwrap();
    assert_eq!(probe.height, 240);
    assert!(probe.duration > 1.0, "{}", probe.duration);
    std::fs::remove_dir_all(dir).unwrap();
}

#[test]
fn a_countdown_delays_the_recording() {
    if pixel_media::capture::System::current().is_none() {
        return;
    }
    let mut app = App::default();
    app.countdown = 5;
    app.record_soon(std::path::Path::new("never-written"))
        .unwrap();
    assert!(app.monitor.session.is_none());
    assert_eq!(app.waiting(), Some(5));
}
