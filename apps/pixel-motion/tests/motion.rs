//! Builds an animation through the interface, saves it and exports it.

use pixel_media::ffmpeg;
use pixel_motion::scene::{Kind, Preset, Property};
use pixel_motion::App;
use pixel_ui::testing::Harness;
use pixel_ui::PixelApp;

fn wait(h: &mut Harness<App>) {
    for _ in 0..6000 {
        h.frame(Vec::new());
        if !h.host.app.busy() {
            return;
        }
        std::thread::sleep(std::time::Duration::from_millis(10));
    }
    panic!("the export did not finish");
}

#[test]
fn animate_save_and_export() {
    let dir = std::env::temp_dir().join(format!("pixel-motion-test-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let mut h = Harness::new(App::default(), 1280.0, 800.0);
    h.frame(Vec::new());
    let app = &mut h.host.app;
    app.scene.duration = 1.0;
    (app.scene.width, app.scene.height) = (320, 180);
    app.add(Kind::Text {
        text: "Hola".into(),
        size: 60.0,
    });
    app.scene.layers[0].apply(Preset::Pop, 0.0, 0.5);
    app.commit();
    app.add(Kind::Ellipse {
        width: 40.0,
        height: 40.0,
    });
    h.frame(Vec::new());
    assert_eq!(h.host.app.scene.layers.len(), 2);
    h.host.app.undo();
    assert_eq!(h.host.app.scene.layers.len(), 1);
    h.host.app.redo();
    assert_eq!(h.host.app.scene.layers.len(), 2);

    for (tag, name) in [("save", "a"), ("gif", "a"), ("png", "a")] {
        h.host
            .app
            .file_chosen(tag, dir.join(name), &mut h.host.shell);
        wait(&mut h);
    }
    assert!(std::fs::read(dir.join("a.gif"))
        .unwrap()
        .starts_with(b"GIF89a"));
    assert!(dir.join("a.png").exists());
    if ffmpeg::available() {
        h.host
            .app
            .file_chosen("mp4", dir.join("a"), &mut h.host.shell);
        wait(&mut h);
        let video = ffmpeg::probe(&dir.join("a.mp4")).unwrap();
        assert_eq!((video.width, video.height), (320, 180));
        assert!((video.duration - 1.0).abs() < 0.2);
    }

    let mut other = Harness::new(App::default(), 390.0, 780.0);
    other
        .host
        .app
        .file_chosen("open", dir.join("a.pixel"), &mut other.host.shell);
    other.frame(Vec::new());
    assert_eq!(other.host.app.scene, h.host.app.scene);
    assert_eq!(
        other.host.app.scene.layers[0]
            .channel(Property::Scale)
            .keys
            .len(),
        2
    );
    std::fs::remove_dir_all(dir).unwrap();
}

#[test]
fn the_mp4_carries_the_sound() {
    if !pixel_media::ffmpeg::available() {
        return;
    }
    let dir = std::env::temp_dir().join(format!("pixel-motion-sound-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let tone = dir.join("tone.wav");
    let args: Vec<std::ffi::OsString> = ["-f", "lavfi", "-i", "sine=duration=0.3"]
        .map(Into::into)
        .into_iter()
        .chain([tone.clone().into()])
        .collect();
    pixel_media::ffmpeg::run_job(&args).unwrap();
    let scene = pixel_motion::scene::Scene {
        width: 64,
        height: 64,
        fps: 10,
        duration: 1.0,
        sound: Some(tone),
        ..Default::default()
    };
    let file = pixel_motion::export::mp4(&scene, &dir.join("out")).unwrap();
    let probe = pixel_media::ffmpeg::probe(&file).unwrap();
    // The short tone is padded to the length of the animation.
    assert!(probe.has_audio && probe.has_video);
    assert!((probe.duration - 1.0).abs() < 0.2, "{}", probe.duration);
    std::fs::remove_dir_all(dir).unwrap();
}
