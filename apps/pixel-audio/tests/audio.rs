//! Imports a real file, edits it, exports the mix and reopens the project.

use egui::pos2;
use pixel_audio::App;
use pixel_media::audio::{decode, save_wav, AudioBuffer};
use pixel_ui::testing::Harness;
use pixel_ui::PixelApp;

fn wait(h: &mut Harness<App>) {
    for _ in 0..500 {
        h.frame(Vec::new());
        if !h.host.app.busy() {
            return;
        }
        std::thread::sleep(std::time::Duration::from_millis(10));
    }
    panic!("background work did not finish");
}

#[test]
fn import_edit_export_and_reopen() {
    let dir = std::env::temp_dir().join(format!("pixel-audio-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let tone: Vec<f32> = (0..44_100 * 2 * 2)
        .map(|i| ((i / 2) as f32 * 0.06).sin() * 0.5)
        .collect();
    save_wav(&AudioBuffer::new(44_100, tone), &dir.join("tone.wav")).unwrap();

    let mut h = Harness::new(App::default(), 1280.0, 800.0);
    h.host
        .app
        .file_dropped(dir.join("tone.wav"), &mut h.host.shell);
    wait(&mut h);
    let app = &mut h.host.app;
    assert_eq!(app.timeline.tracks[0].clips.len(), 1);
    assert!((app.timeline.duration() - 2.0).abs() < 0.01);

    app.playhead = 1.0;
    app.split();
    assert_eq!(app.timeline.tracks[0].clips.len(), 2);
    app.undo();
    assert_eq!(app.timeline.tracks[0].clips.len(), 1);
    app.redo();
    app.selected = Some((0, 1));
    app.delete();
    assert!((app.timeline.duration() - 1.0).abs() < 0.01);

    app.file_chosen("export", dir.join("mix"), &mut h.host.shell);
    app.file_chosen("save", dir.join("song"), &mut h.host.shell);
    wait(&mut h);
    assert!(!h.host.app.unsaved());
    let mix = decode(&dir.join("mix.wav")).unwrap();
    assert!((mix.duration() - 1.0).abs() < 0.01);

    if pixel_media::ffmpeg::available() {
        h.host
            .app
            .file_chosen("export", dir.join("mix.flac"), &mut h.host.shell);
        wait(&mut h);
        let flac = decode(&dir.join("mix.flac")).unwrap();
        assert!((flac.duration() - 1.0).abs() < 0.01);
    }

    let mut other = Harness::new(App::default(), 1280.0, 800.0);
    other
        .host
        .app
        .file_chosen("open", dir.join("song.pixel"), &mut other.host.shell);
    wait(&mut other);
    assert_eq!(other.host.app.timeline, h.host.app.timeline);
    assert!(!other.host.app.sources[0].peaks.is_empty());
    std::fs::remove_dir_all(dir).unwrap();
}

#[test]
fn dragging_a_clip_moves_it_and_can_be_undone() {
    let dir = std::env::temp_dir().join(format!("pixel-audio-drag-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    save_wav(
        &AudioBuffer::new(44_100, vec![0.2; 44_100 * 2 * 2]),
        &dir.join("a.wav"),
    )
    .unwrap();
    let mut h = Harness::new(App::default(), 1280.0, 800.0);
    h.host
        .app
        .file_dropped(dir.join("a.wav"), &mut h.host.shell);
    wait(&mut h);
    // Let the entrance animations finish.
    for _ in 0..60 {
        h.frame(Vec::new());
    }
    let start = h.host.app.timeline.tracks[0].clips[0].start;
    // The clip is 160 points wide, at the left of the first lane.
    for y in [150.0, 160.0, 170.0, 180.0, 190.0] {
        h.drag(pos2(330.0, y), pos2(530.0, y));
        if h.host.app.timeline.tracks[0].clips[0].start != start {
            break;
        }
    }
    assert!(h.host.app.timeline.tracks[0].clips[0].start > 1.0);
    h.host.app.undo();
    assert_eq!(h.host.app.timeline.tracks[0].clips[0].start, start);
    std::fs::remove_dir_all(dir).unwrap();
}

#[test]
fn narrow_screens_lay_out() {
    let mut h = Harness::new(App::default(), 390.0, 780.0);
    for _ in 0..3 {
        assert!(h.frame(Vec::new()) > 10);
    }
}

#[test]
fn a_sound_in_use_is_not_recorded_over() {
    let mut app = pixel_audio::App::default();
    let file = std::env::temp_dir().join("pixel-audio-in-use.wav");
    app.import(file.clone());
    assert!(app.record(&file).is_err());
    assert!(!app.recording());
}
