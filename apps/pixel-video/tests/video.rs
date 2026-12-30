//! Imports real media, edits it and exports a video. Skipped without FFmpeg.

use pixel_media::ffmpeg;
use pixel_ui::testing::Harness;
use pixel_ui::PixelApp;
use pixel_video::App;

fn wait(h: &mut Harness<App>) {
    for _ in 0..3000 {
        h.frame(Vec::new());
        if !h.host.app.busy() {
            return;
        }
        std::thread::sleep(std::time::Duration::from_millis(10));
    }
    panic!("background work did not finish");
}

#[test]
fn import_edit_and_export() {
    if !ffmpeg::available() {
        eprintln!("FFmpeg is not installed: skipped");
        return;
    }
    let dir = std::env::temp_dir().join(format!("pixel-video-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    ffmpeg::run_job(
        &[
            "-f",
            "lavfi",
            "-i",
            "testsrc=s=320x180:d=2",
            "-f",
            "lavfi",
            "-i",
            "sine=d=2",
            "-shortest",
            "-pix_fmt",
            "yuv420p",
        ]
        .iter()
        .map(|a| a.into())
        .chain([dir.join("clip.mp4").into_os_string()])
        .collect::<Vec<_>>(),
    )
    .unwrap();
    let image = pixel_renderer::Raster::filled(64, 36, [0, 200, 90, 255]);
    pixel_media::images::save_png(&image, &dir.join("title.png")).unwrap();

    let mut h = Harness::new(App::default(), 1280.0, 800.0);
    h.host
        .app
        .file_dropped(dir.join("clip.mp4"), &mut h.host.shell);
    wait(&mut h);
    h.host
        .app
        .file_dropped(dir.join("title.png"), &mut h.host.shell);
    wait(&mut h);
    let app = &mut h.host.app;
    assert_eq!(app.timeline.tracks[0].clips.len(), 2);
    assert!((app.timeline.duration() - 7.0).abs() < 0.2);
    app.selected = Some((0, 0));
    app.playhead = 1.0;
    app.split();
    assert_eq!(app.timeline.tracks[0].clips.len(), 3);
    app.undo();

    // A title, colour correction and balance must all survive the export.
    app.playhead = 0.5;
    app.add_title(&dir.join("titles"), "Hola").unwrap();
    assert_eq!(app.timeline.layers_at(1.0).len(), 2);
    let clip = &mut app.timeline.tracks[0].clips[0];
    clip.brightness = 0.1;
    clip.contrast = 1.2;
    clip.saturation = 0.5;
    clip.volume = 0.8;
    app.timeline.tracks[0].pan = -0.5;
    // The video clip (2 s) at double speed pulls the still image back by 1 s.
    app.timeline.set_speed(0, 0, 2.0);
    app.settings.width = 320;
    app.settings.height = 180;
    app.file_chosen("save", dir.join("movie"), &mut h.host.shell);
    app.file_chosen("export", dir.join("out"), &mut h.host.shell);
    wait(&mut h);
    let out = ffmpeg::probe(&dir.join("out.mp4")).unwrap();
    assert!(out.has_video && out.has_audio);
    assert_eq!((out.width, out.height), (320, 180));
    assert!((out.duration - 6.0).abs() < 0.3);

    let mut other = Harness::new(App::default(), 390.0, 780.0);
    other
        .host
        .app
        .file_chosen("open", dir.join("movie.pixel"), &mut other.host.shell);
    wait(&mut other);
    assert_eq!(other.host.app.timeline, h.host.app.timeline);
    std::fs::remove_dir_all(dir).unwrap();
}

#[test]
fn a_dissolve_mixes_both_pictures_in_the_exported_video() {
    if !ffmpeg::available() {
        eprintln!("FFmpeg is not installed: skipped");
        return;
    }
    let dir = std::env::temp_dir().join(format!("pixel-dissolve-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let mut h = Harness::new(App::default(), 1280.0, 800.0);
    for (name, color) in [
        ("red.png", [255, 0, 0, 255]),
        ("blue.png", [0, 0, 255, 255]),
    ] {
        let image = pixel_renderer::Raster::filled(64, 36, color);
        pixel_media::images::save_png(&image, &dir.join(name)).unwrap();
        h.host.app.file_dropped(dir.join(name), &mut h.host.shell);
        wait(&mut h);
    }
    let app = &mut h.host.app;
    app.selected = Some((0, 1));
    app.dissolve(2.0);
    app.settings.width = 160;
    app.settings.height = 90;
    let start = app.timeline.tracks[1].clips[0].start;
    app.file_chosen("export", dir.join("out"), &mut h.host.shell);
    wait(&mut h);
    let frame = dir.join("frame.png");
    ffmpeg::run_job(&[
        "-ss".into(),
        format!("{:.2}", start + 1.0).into(),
        "-i".into(),
        dir.join("out.mp4").into_os_string(),
        "-frames:v".into(),
        "1".into(),
        frame.clone().into_os_string(),
    ])
    .unwrap();
    let pixel = pixel_media::images::load(&frame).unwrap();
    let middle = (45 * 160 + 80) * 4;
    let [red, blue] = [pixel.pixels[middle], pixel.pixels[middle + 2]];
    assert!(
        (80..180).contains(&red) && (80..180).contains(&blue),
        "{red} {blue}"
    );
    std::fs::remove_dir_all(dir).unwrap();
}
