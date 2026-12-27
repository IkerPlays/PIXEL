//! Real FFmpeg round trip. Skipped (with a notice) when FFmpeg is not installed,
//! unless `PIXEL_REQUIRE_FFMPEG` is set, as it is on CI.

use pixel_media::ffmpeg;
use pixel_media::timeline::{Source, Timeline, Track, TrackKind};
use pixel_media::MediaKind;

#[test]
fn probe_preview_and_export() {
    if !ffmpeg::available() {
        assert!(
            std::env::var_os("PIXEL_REQUIRE_FFMPEG").is_none(),
            "FFmpeg is required"
        );
        eprintln!("FFmpeg not installed: test skipped");
        return;
    }
    let dir = std::env::temp_dir().join(format!("pixel-ffmpeg-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let input = dir.join("in put.mp4");
    let args = [
        "-f",
        "lavfi",
        "-i",
        "testsrc=size=160x90:rate=15:duration=2",
        "-f",
        "lavfi",
        "-i",
        "sine=frequency=440:duration=2",
        "-pix_fmt",
        "yuv420p",
        "-shortest",
    ];
    let mut args: Vec<std::ffi::OsString> = args.iter().map(Into::into).collect();
    args.push(input.clone().into());
    ffmpeg::run_job(&args).unwrap();

    let probe = ffmpeg::probe(&input).unwrap();
    assert!(probe.has_video && probe.has_audio && probe.width == 160);
    assert_eq!(
        ffmpeg::frame(&input, 0.5, 64, 36).unwrap().pixels.len(),
        64 * 36 * 4
    );
    let audio = ffmpeg::decode_audio(&input).unwrap();
    assert!((audio.duration() - 2.0).abs() < 0.2);

    let sources = [Source::new(
        input,
        MediaKind::Video,
        probe.duration,
        Some(audio),
    )];
    let mut timeline = Timeline {
        tracks: vec![Track::new("V1", TrackKind::Video)],
    };
    timeline.append(0, 0, probe.duration);
    timeline.split(0, 0, 1.0);
    timeline.tracks[0].clips[1].start = 1.5;
    let out = dir.join("out.mp4");
    let settings = ffmpeg::ExportSettings {
        width: 320,
        height: 180,
        fps: 15,
    };
    ffmpeg::export(&timeline, &sources, settings, &out).unwrap();
    let result = ffmpeg::probe(&out).unwrap();
    assert!(result.has_video && result.has_audio);
    assert_eq!((result.width, result.height), (320, 180));
    assert!((result.duration - 2.5).abs() < 0.2, "{}", result.duration);
    std::fs::remove_dir_all(dir).unwrap();
}
