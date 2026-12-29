//! Integration with the FFmpeg command line tools. FFmpeg runs as a separate process,
//! so PIXEL does not link or redistribute it. `PIXEL_FFMPEG` overrides the binary.

use pixel_core::{Error, Result};
use pixel_renderer::Raster;
use std::ffi::OsString;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

fn tool(name: &str) -> PathBuf {
    if let Some(custom) = std::env::var_os("PIXEL_FFMPEG") {
        // `ffprobe` sits next to it and is named alike (`libffprobe.so` on Android).
        let custom = PathBuf::from(custom);
        let file = custom.file_name().unwrap_or_default().to_string_lossy();
        return custom.with_file_name(file.replace("ffmpeg", name));
    }
    // Next to the application first (portable installs), then the PATH.
    let file = format!("{name}{}", std::env::consts::EXE_SUFFIX);
    std::env::current_exe()
        .ok()
        .and_then(|exe| exe.parent().map(|d| d.join(&file)))
        .filter(|p| p.is_file())
        .unwrap_or_else(|| PathBuf::from(file))
}

pub(crate) fn command(name: &str) -> Command {
    let mut cmd = Command::new(tool(name));
    cmd.stdin(Stdio::null());
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(0x0800_0000); // CREATE_NO_WINDOW
    }
    cmd
}

fn run(mut cmd: Command) -> Result<Vec<u8>> {
    let out = cmd
        .output()
        .map_err(|e| Error::msg(format!("FFmpeg is not available: {e}")))?;
    if out.status.success() {
        return Ok(out.stdout);
    }
    let text = String::from_utf8_lossy(&out.stderr);
    let tail: Vec<&str> = text.lines().rev().take(4).collect();
    Err(Error::msg(format!(
        "FFmpeg failed: {}",
        tail.into_iter().rev().collect::<Vec<_>>().join(" | ")
    )))
}

/// Paths starting with `-` must not be parsed as options.
pub fn arg_path(path: &Path) -> OsString {
    if path.as_os_str().to_string_lossy().starts_with('-') {
        Path::new(".").join(path).into_os_string()
    } else {
        path.as_os_str().to_owned()
    }
}

pub fn available() -> bool {
    let mut cmd = command("ffmpeg");
    cmd.arg("-version");
    run(cmd).is_ok()
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Probe {
    pub duration: f64,
    pub width: u32,
    pub height: u32,
    pub has_video: bool,
    pub has_audio: bool,
}

pub fn probe(path: &Path) -> Result<Probe> {
    let mut cmd = command("ffprobe");
    cmd.args([
        "-v",
        "error",
        "-print_format",
        "json",
        "-show_format",
        "-show_streams",
    ])
    .arg(arg_path(path));
    let json: serde_json::Value =
        serde_json::from_slice(&run(cmd)?).map_err(|e| Error::msg(e.to_string()))?;
    let mut probe = Probe {
        duration: json["format"]["duration"]
            .as_str()
            .and_then(|d| d.parse().ok())
            .unwrap_or(0.0),
        ..Probe::default()
    };
    for s in json["streams"].as_array().into_iter().flatten() {
        match s["codec_type"].as_str() {
            Some("video") => {
                probe.has_video = true;
                probe.width = s["width"].as_u64().unwrap_or(0) as u32;
                probe.height = s["height"].as_u64().unwrap_or(0) as u32;
            }
            Some("audio") => probe.has_audio = true,
            _ => {}
        }
    }
    Ok(probe)
}

/// One frame at `seconds`, scaled and letterboxed to exactly `width` x `height`.
pub fn frame(path: &Path, seconds: f64, width: usize, height: usize) -> Result<Raster> {
    let filter = format!(
        "scale={width}:{height}:force_original_aspect_ratio=decrease,pad={width}:{height}:(ow-iw)/2:(oh-ih)/2"
    );
    let mut cmd = command("ffmpeg");
    cmd.args([
        "-v",
        "error",
        "-ss",
        &format!("{:.3}", seconds.max(0.0)),
        "-i",
    ])
    .arg(arg_path(path))
    .args([
        "-frames:v",
        "1",
        "-vf",
        &filter,
        "-f",
        "rawvideo",
        "-pix_fmt",
        "rgba",
        "-",
    ]);
    Raster::from_rgba(width, height, run(cmd)?)
        .ok_or_else(|| Error::msg("no frame at that position"))
}

/// Extracts the audio track of any media file as a temporary WAV and decodes it.
pub fn decode_audio(path: &Path) -> Result<crate::audio::AudioBuffer> {
    static NEXT: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
    let n = NEXT.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    let tmp = std::env::temp_dir().join(format!("pixel-audio-{}-{n}.wav", std::process::id()));
    let mut cmd = command("ffmpeg");
    cmd.args(["-v", "error", "-y", "-i"])
        .arg(arg_path(path))
        .args(["-vn", "-ac", "2", "-ar", "48000", "-c:a", "pcm_s16le"])
        .arg(&tmp);
    let result = run(cmd).and_then(|_| crate::audio::decode(&tmp));
    let _ = std::fs::remove_file(&tmp);
    result
}

/// Converts between formats; the output format follows the extension.
pub fn convert(input: &Path, output: &Path) -> Result<()> {
    let mut cmd = command("ffmpeg");
    cmd.args(["-v", "error", "-y", "-i"])
        .arg(arg_path(input))
        .arg(arg_path(output));
    run(cmd).map(drop)
}

/// Runs an arbitrary FFmpeg job (arguments are passed directly, never through a shell).
pub fn run_job(args: &[OsString]) -> Result<()> {
    let mut cmd = command("ffmpeg");
    cmd.args(["-v", "error", "-y"]).args(args);
    run(cmd).map(drop)
}

/// Frames of one file decoded continuously by a background FFmpeg process.
pub struct VideoStream {
    child: std::process::Child,
    frames: std::sync::mpsc::Receiver<Raster>,
}

impl VideoStream {
    pub fn open(path: &Path, from: f64, width: usize, height: usize, fps: u32) -> Result<Self> {
        use std::io::Read;
        let filter = format!(
            "fps={fps},scale={width}:{height}:force_original_aspect_ratio=decrease,pad={width}:{height}:(ow-iw)/2:(oh-ih)/2"
        );
        let mut cmd = command("ffmpeg");
        cmd.args(["-v", "error", "-ss", &format!("{:.3}", from.max(0.0)), "-i"])
            .arg(arg_path(path))
            .args([
                "-an", "-vf", &filter, "-f", "rawvideo", "-pix_fmt", "rgba", "-",
            ])
            .stdout(Stdio::piped())
            .stderr(Stdio::null());
        let mut child = cmd
            .spawn()
            .map_err(|e| Error::msg(format!("FFmpeg is not available: {e}")))?;
        let mut out = child
            .stdout
            .take()
            .ok_or_else(|| Error::msg("no FFmpeg output"))?;
        // A small bound keeps memory low: FFmpeg waits until frames are consumed.
        let (tx, frames) = std::sync::mpsc::sync_channel(4);
        std::thread::spawn(move || loop {
            let mut data = vec![0; width * height * 4];
            if out.read_exact(&mut data).is_err() {
                break;
            }
            let Some(frame) = Raster::from_rgba(width, height, data) else {
                break;
            };
            if tx.send(frame).is_err() {
                break;
            }
        });
        Ok(Self { child, frames })
    }

    pub fn try_next(&self) -> Option<Raster> {
        self.frames.try_recv().ok()
    }
}

impl Drop for VideoStream {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ExportSettings {
    pub width: u32,
    pub height: u32,
    pub fps: u32,
}

impl Default for ExportSettings {
    fn default() -> Self {
        Self {
            width: 1280,
            height: 720,
            fps: 30,
        }
    }
}

/// Builds the FFmpeg arguments that render a timeline to one video file.
pub fn export_args(
    timeline: &crate::timeline::Timeline,
    sources: &[crate::timeline::Source],
    settings: ExportSettings,
    codec: &str,
    output: &Path,
) -> Result<Vec<OsString>> {
    use crate::timeline::TrackKind;
    let total = timeline.duration();
    if total <= 0.0 {
        return Err(Error::msg("the timeline is empty"));
    }
    let ExportSettings { width, height, fps } = settings;
    let (width, height) = (width & !1, height & !1);
    let mut args: Vec<OsString> = Vec::new();
    let mut filters = vec![format!(
        "color=c=black:s={width}x{height}:r={fps}:d={total:.3}[base]"
    )];
    let mut video = "base".to_string();
    let mut audio = Vec::new();
    let mut inputs = 0;
    let solo = timeline.tracks.iter().any(|t| t.solo);
    for track in &timeline.tracks {
        let audible = !track.mute && (!solo || track.solo);
        for clip in &track.clips {
            let source = sources
                .get(clip.source)
                .ok_or_else(|| Error::msg("a clip refers to missing media"))?;
            let shows = track.kind == TrackKind::Video && !track.mute;
            let sounds = audible && source.audio.is_some();
            if !shows && !sounds {
                continue;
            }
            if source.kind == crate::MediaKind::Image {
                args.extend(["-loop".into(), "1".into()]);
            } else {
                args.extend(["-ss".into(), format!("{:.3}", clip.from).into()]);
            }
            // Images have no time of their own; other files are read at theirs.
            let read = if source.kind == crate::MediaKind::Image {
                clip.length()
            } else {
                clip.to - clip.from
            };
            args.extend(["-t".into(), format!("{read:.3}").into(), "-i".into()]);
            args.push(arg_path(&source.path));
            let i = inputs;
            inputs += 1;
            // Fades are applied while the clip's own time still starts at zero.
            let fade = |filter: &str, extra: &str| {
                let mut out = String::new();
                if clip.fade_in > 0.0 {
                    out += &format!(",{filter}=t=in:st=0:d={:.3}{extra}", clip.fade_in);
                }
                if clip.fade_out > 0.0 {
                    let from = (clip.length() - clip.fade_out).max(0.0);
                    out += &format!(",{filter}=t=out:st={from:.3}:d={:.3}{extra}", clip.fade_out);
                }
                out
            };
            if shows {
                // Pictures keep their transparency, so titles show what is below.
                let (keep, border) = if source.kind == crate::MediaKind::Image {
                    ("format=rgba,", ":color=black@0")
                } else {
                    ("", "")
                };
                // lutyuv and hue are part of the LGPL build, unlike eq.
                let mut grade = String::new();
                if clip.brightness != 0.0 || clip.contrast != 1.0 {
                    grade += &format!(
                        ",lutyuv=y='clip((val-128)*{:.3}+128+{:.1},0,255)'",
                        clip.contrast,
                        clip.brightness * 255.0
                    );
                }
                if clip.saturation != 1.0 {
                    grade += &format!(",hue=s={:.3}", clip.saturation);
                }
                filters.push(format!(
                    "[{i}:v]{keep}scale={width}:{height}:force_original_aspect_ratio=decrease,pad={width}:{height}:(ow-iw)/2:(oh-ih)/2{border},setsar=1,setpts=(PTS-STARTPTS)/{:.4},format=yuva420p{grade}{},setpts=PTS+{:.3}/TB[v{i}]",
                    if source.kind == crate::MediaKind::Image {
                        1.0
                    } else {
                        clip.speed
                    },
                    fade("fade", ":alpha=1"),
                    clip.start
                ));
                filters.push(format!(
                    "[{video}][v{i}]overlay=eof_action=pass:enable='between(t,{:.3},{:.3})'[o{i}]",
                    clip.start,
                    clip.end()
                ));
                video = format!("o{i}");
            }
            if sounds {
                let delay = (clip.start * 1000.0).round() as u64;
                // Played like a tape: the pitch follows the speed, as in the preview.
                let tempo = if clip.speed == 1.0 {
                    String::new()
                } else {
                    format!(",asetrate={:.0},aresample=48000", 48000.0 * clip.speed)
                };
                filters.push(format!(
                    "[{i}:a]aresample=48000{tempo},aformat=channel_layouts=stereo,pan=stereo|c0={:.3}*c0|c1={:.3}*c1,volume={:.3}{},adelay={delay}:all=1[a{i}]",
                    (1.0 - track.pan).min(1.0),
                    (1.0 + track.pan).min(1.0),
                    track.gain * clip.volume,
                    fade("afade", "")
                ));
                audio.push(format!("[a{i}]"));
            }
        }
    }
    if !audio.is_empty() {
        filters.push(format!(
            "{}amix=inputs={}:normalize=0[aout]",
            audio.concat(),
            audio.len()
        ));
    }
    args.extend(["-filter_complex".into(), filters.join(";").into()]);
    args.extend(["-map".into(), format!("[{video}]").into()]);
    if !audio.is_empty() {
        args.extend(["-map".into(), "[aout]".into(), "-c:a".into(), "aac".into()]);
    }
    if codec != "libx264" {
        // These encoders would otherwise use a very low default bit rate.
        let bit_rate = (width as u64 * height as u64 * fps as u64) / 8;
        args.extend(["-b:v".into(), bit_rate.to_string().into()]);
    }
    args.extend([
        "-c:v".into(),
        codec.into(),
        "-pix_fmt".into(),
        "yuv420p".into(),
        "-t".into(),
        format!("{total:.3}").into(),
    ]);
    args.push(arg_path(output));
    Ok(args)
}

/// Renders the timeline. Uses H.264 when the installed FFmpeg has it, else MPEG-4.
pub fn export(
    timeline: &crate::timeline::Timeline,
    sources: &[crate::timeline::Source],
    settings: ExportSettings,
    output: &Path,
) -> Result<()> {
    encode(|codec| export_args(timeline, sources, settings, codec, output))
}

/// Joins the numbered images `frame-00000.png`… of a folder into a video.
pub fn encode_frames(folder: &Path, fps: u32, size: (u32, u32), output: &Path) -> Result<()> {
    encode(|codec| {
        let (width, height) = (size.0 & !1, size.1 & !1);
        let mut args: Vec<OsString> = vec![
            "-framerate".into(),
            fps.to_string().into(),
            "-i".into(),
            folder.join("frame-%05d.png").into(),
            "-vf".into(),
            format!("crop={width}:{height}:0:0").into(),
        ];
        if codec != "libx264" {
            let bit_rate = (width as u64 * height as u64 * fps as u64) / 8;
            args.extend(["-b:v".into(), bit_rate.to_string().into()]);
        }
        args.extend([
            "-c:v".into(),
            codec.into(),
            "-pix_fmt".into(),
            "yuv420p".into(),
        ]);
        args.push(arg_path(output));
        Ok(args)
    })
}

/// Runs a render with the best video encoder that works.
fn encode(args: impl Fn(&str) -> Result<Vec<OsString>>) -> Result<()> {
    let mut cmd = command("ffmpeg");
    cmd.args(["-hide_banner", "-encoders"]);
    let encoders = String::from_utf8_lossy(&run(cmd)?).into_owned();
    let mut error = None;
    // Best first; a phone's hardware encoder may refuse a size, so there is a fallback.
    for codec in ["libx264", "h264_mediacodec", "mpeg4"] {
        if codec != "mpeg4" && !encoders.contains(codec) {
            continue;
        }
        match run_job(&args(codec)?) {
            Ok(()) => return Ok(()),
            Err(e) => error = Some(e),
        }
    }
    Err(error.unwrap_or_else(|| Error::msg("no video encoder is available")))
}
