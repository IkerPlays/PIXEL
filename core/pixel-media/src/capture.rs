//! Screen, camera and microphone capture with FFmpeg, to a file or an RTMP server.

use crate::ffmpeg;
use pixel_core::{Error, Result};
use serde::{Deserialize, Serialize};
use std::ffi::OsString;
use std::io::{BufRead, BufReader, Write};
use std::path::{Path, PathBuf};
use std::process::{Child, ChildStdin, Stdio};
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::{Arc, Mutex};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum System {
    Linux,
    Windows,
    Mac,
}

impl System {
    /// `None` where FFmpeg cannot capture from a separate process (phones).
    pub fn current() -> Option<System> {
        if cfg!(target_os = "linux") {
            Some(System::Linux)
        } else if cfg!(windows) {
            Some(System::Windows)
        } else if cfg!(target_os = "macos") {
            Some(System::Mac)
        } else {
            None
        }
    }

    /// The usual name of the first microphone.
    pub fn default_microphone(self) -> &'static str {
        match self {
            System::Linux => "default",
            System::Windows => "Microphone",
            System::Mac => "0",
        }
    }

    /// The usual name of the device that hears what the computer plays. Windows needs
    /// "Stereo Mix" turned on, and macOS a virtual device such as BlackHole.
    pub fn default_desktop(self) -> &'static str {
        match self {
            System::Linux => "@DEFAULT_MONITOR@",
            System::Windows => "Stereo Mix",
            System::Mac => "1",
        }
    }

    pub fn default_camera(self) -> &'static str {
        match self {
            System::Linux => "/dev/video0",
            System::Windows => "Integrated Camera",
            System::Mac => "0",
        }
    }
}

/// A camera or a sound source this computer has.
#[derive(Debug, Clone, PartialEq)]
pub struct Device {
    /// What to give FFmpeg.
    pub id: String,
    pub name: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DeviceKind {
    Camera,
    Sound,
}

/// The devices found now; empty if they cannot be listed.
pub fn devices(system: System, kind: DeviceKind) -> Vec<Device> {
    // FFmpeg and pactl answer on different streams and FFmpeg always "fails".
    let listing = |mut command: std::process::Command, error: bool| {
        command.output().map_or_else(
            |_| String::new(),
            |o| String::from_utf8_lossy(if error { &o.stderr } else { &o.stdout }).into_owned(),
        )
    };
    match system {
        System::Linux if kind == DeviceKind::Camera => cameras_of(Path::new("/dev")),
        System::Linux => {
            let mut command = std::process::Command::new("pactl");
            command
                .args(["list", "short", "sources"])
                .env("LC_ALL", "C");
            pulse_sources(&listing(command, false))
        }
        System::Windows => {
            let mut command = ffmpeg::command("ffmpeg");
            command.args([
                "-hide_banner",
                "-list_devices",
                "true",
                "-f",
                "dshow",
                "-i",
                "dummy",
            ]);
            dshow_devices(&listing(command, true), kind)
        }
        System::Mac => {
            let mut command = ffmpeg::command("ffmpeg");
            command.args(["-hide_banner", "-f", "avfoundation"]);
            command.args(["-list_devices", "true", "-i", ""]);
            avfoundation_devices(&listing(command, true), kind)
        }
    }
}

fn cameras_of(dev: &Path) -> Vec<Device> {
    let mut found: Vec<Device> = std::fs::read_dir(dev)
        .into_iter()
        .flatten()
        .flatten()
        .filter_map(|entry| {
            let file = entry.file_name().into_string().ok()?;
            file.strip_prefix("video")?.parse::<u32>().ok()?;
            let label = format!("/sys/class/video4linux/{file}/name");
            let id = entry.path().to_string_lossy().into_owned();
            let name =
                std::fs::read_to_string(label).map_or_else(|_| id.clone(), |n| n.trim().to_owned());
            Some(Device { id, name })
        })
        .collect();
    found.sort_by(|a, b| a.id.len().cmp(&b.id.len()).then_with(|| a.id.cmp(&b.id)));
    found
}

fn pulse_sources(text: &str) -> Vec<Device> {
    text.lines()
        .filter_map(|line| line.split('\t').nth(1))
        .map(|id| Device {
            id: id.to_owned(),
            name: id.to_owned(),
        })
        .collect()
}

/// Both the lines that end in `(video)` and the older titled sections.
fn dshow_devices(text: &str, kind: DeviceKind) -> Vec<Device> {
    let mut section = None;
    let mut found = Vec::new();
    for line in text.lines() {
        if line.contains("DirectShow video devices") {
            section = Some(DeviceKind::Camera);
        } else if line.contains("DirectShow audio devices") {
            section = Some(DeviceKind::Sound);
        }
        if line.contains("Alternative name") {
            continue;
        }
        let mut quoted = line.split('"');
        let (Some(_), Some(name), Some(after)) = (quoted.next(), quoted.next(), quoted.next())
        else {
            continue;
        };
        let this = if after.contains("(video)") {
            Some(DeviceKind::Camera)
        } else if after.contains("(audio)") {
            Some(DeviceKind::Sound)
        } else {
            section
        };
        if this == Some(kind) {
            found.push(Device {
                id: name.to_owned(),
                name: name.to_owned(),
            });
        }
    }
    found
}

fn avfoundation_devices(text: &str, kind: DeviceKind) -> Vec<Device> {
    let mut section = None;
    let mut found = Vec::new();
    for line in text.lines() {
        if line.contains("AVFoundation video devices") {
            section = Some(DeviceKind::Camera);
        } else if line.contains("AVFoundation audio devices") {
            section = Some(DeviceKind::Sound);
        } else if section == Some(kind) {
            // `[AVFoundation indev @ 0x1] [0] FaceTime HD Camera`
            let entry = line
                .rsplit_once("] [")
                .and_then(|(_, rest)| rest.split_once("] "));
            if let Some((id, name)) = entry {
                found.push(Device {
                    id: id.to_owned(),
                    name: name.to_owned(),
                });
            }
        }
    }
    found
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub enum Video {
    /// The whole screen.
    #[default]
    Screen,
    /// Part of the screen in pixels; not on macOS.
    Region {
        x: u32,
        y: u32,
        width: u32,
        height: u32,
    },
    Camera(String),
    /// Moving colour bars, to try things out.
    Test,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum Corner {
    #[default]
    TopLeft,
    TopRight,
    BottomLeft,
    BottomRight,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    pub video: Video,
    /// A microphone or other sound device; empty records no sound.
    pub audio: String,
    /// Percent of the loudness of `audio`, 0 to 200.
    pub volume: u32,
    /// A second sound device, mixed with the first: what the computer plays.
    pub desktop: String,
    pub desktop_volume: u32,
    /// A picture laid over a corner; empty for none.
    pub overlay: String,
    pub corner: Corner,
    /// Flips the picture left to right, as a camera looks in a mirror.
    pub mirror: bool,
    /// Added light, -100 to 100.
    pub brightness: i32,
    /// Percent, 0 to 200.
    pub contrast: u32,
    /// Percent of the colour strength, 0 to 200.
    pub saturation: u32,
    pub fps: u32,
    /// Output height in pixels; the width follows the source.
    pub height: u32,
    /// Video kilobits per second.
    pub bitrate: u32,
    /// Phones: the front camera floats in a circle over everything, and so is recorded.
    pub bubble: bool,
    /// Phones: buttons float over other applications during a capture.
    pub floating: bool,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            video: Video::Screen,
            audio: String::new(),
            volume: 100,
            desktop: String::new(),
            desktop_volume: 100,
            overlay: String::new(),
            corner: Corner::TopRight,
            mirror: false,
            brightness: 0,
            contrast: 100,
            saturation: 100,
            fps: 30,
            height: 720,
            bitrate: 4500,
            bubble: false,
            floating: true,
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub enum Output {
    File(PathBuf),
    /// Server URL including the stream key: a secret.
    Stream(String),
    /// One picture, to check what is captured.
    Picture(PathBuf),
}

/// Joins a server address and a stream key.
pub fn stream_url(server: &str, key: &str) -> Result<String> {
    let server = server.trim().trim_end_matches('/');
    let key = key.trim();
    if !server.starts_with("rtmp://") && !server.starts_with("rtmps://") {
        return Err(Error::msg("the server must start with rtmp:// or rtmps://"));
    }
    if key.is_empty() || key.contains(char::is_whitespace) {
        return Err(Error::msg("enter the stream key"));
    }
    Ok(format!("{server}/{key}"))
}

impl Settings {
    /// The sound devices to record, with their volume.
    fn sounds(&self) -> Vec<(&str, u32)> {
        [
            (self.audio.trim(), self.volume),
            (self.desktop.trim(), self.desktop_volume),
        ]
        .into_iter()
        .filter(|(device, _)| !device.is_empty())
        .collect()
    }
}

/// Sets the volume of each sound input and mixes them into `[a]`.
fn sound_filter(sounds: &[(&str, u32)]) -> String {
    let one = |input: usize, volume: u32, out: &str| {
        let gain = f64::from(volume.min(200)) / 100.0;
        format!("[{input}:a]volume={gain:.2}[{out}]")
    };
    match sounds {
        [(_, volume)] => one(1, *volume, "a"),
        [(_, first), (_, second)] => format!(
            "{};{};[a1][a2]amix=inputs=2:duration=longest:normalize=0[a]",
            one(1, *first, "a1"),
            one(2, *second, "a2")
        ),
        _ => String::new(),
    }
}

/// The filters of the video source, each followed by a comma. They are all in
/// the LGPL builds of FFmpeg.
fn picture_filters(s: &Settings) -> String {
    let mut out = String::new();
    if s.mirror {
        out.push_str("hflip,");
    }
    let (light, contrast) = (s.brightness.clamp(-100, 100), s.contrast.min(200));
    if light != 0 || contrast != 100 {
        let gain = f64::from(contrast) / 100.0;
        let add = f64::from(light) * 1.28;
        out.push_str(&format!(
            "lutyuv=y='clip((val-128)*{gain:.2}+128+({add:.0}),0,255)',"
        ));
    }
    let saturation = s.saturation.min(200);
    if saturation != 100 {
        out.push_str(&format!("hue=s={:.2},", f64::from(saturation) / 100.0));
    }
    out
}

fn inputs(system: System, s: &Settings, display: &str) -> Vec<String> {
    let fps = s.fps.clamp(1, 120).to_string();
    let mut out: Vec<String> = Vec::new();
    let mut add = |parts: &[&str]| out.extend(parts.iter().map(|p| (*p).to_owned()));
    add(&["-thread_queue_size", "512"]);
    match (&s.video, system) {
        (Video::Test, _) => {
            let source = format!("testsrc2=size=1280x720:rate={fps}");
            add(&["-re", "-f", "lavfi", "-i", &source]);
        }
        (Video::Screen, System::Linux) => {
            add(&["-f", "x11grab", "-framerate", &fps, "-i", display])
        }
        (
            &Video::Region {
                x,
                y,
                width,
                height,
            },
            System::Linux,
        ) => {
            let size = format!("{width}x{height}");
            let at = format!("{display}+{x},{y}");
            add(&[
                "-f",
                "x11grab",
                "-framerate",
                &fps,
                "-video_size",
                &size,
                "-i",
                &at,
            ]);
        }
        (Video::Screen, System::Windows) => {
            add(&["-f", "gdigrab", "-framerate", &fps, "-i", "desktop"])
        }
        (
            &Video::Region {
                x,
                y,
                width,
                height,
            },
            System::Windows,
        ) => {
            let size = format!("{width}x{height}");
            let (x, y) = (x.to_string(), y.to_string());
            add(&[
                "-f",
                "gdigrab",
                "-framerate",
                &fps,
                "-offset_x",
                &x,
                "-offset_y",
                &y,
            ]);
            add(&["-video_size", &size, "-i", "desktop"]);
        }
        (Video::Screen | Video::Region { .. }, System::Mac) => add(&[
            "-f",
            "avfoundation",
            "-framerate",
            &fps,
            "-i",
            "Capture screen 0:none",
        ]),
        (Video::Camera(name), System::Linux) => add(&["-f", "v4l2", "-i", name]),
        (Video::Camera(name), System::Windows) => {
            let device = format!("video={name}");
            add(&["-f", "dshow", "-i", &device]);
        }
        (Video::Camera(name), System::Mac) => {
            let device = format!("{name}:none");
            add(&["-f", "avfoundation", "-framerate", &fps, "-i", &device]);
        }
    }
    for (audio, _) in s.sounds() {
        add(&["-thread_queue_size", "512"]);
        match system {
            _ if s.video == Video::Test && audio == "tone" => {
                add(&["-re", "-f", "lavfi", "-i", "sine=frequency=440"])
            }
            System::Linux => add(&["-f", "pulse", "-i", audio]),
            System::Windows => {
                let device = format!("audio={audio}");
                add(&["-f", "dshow", "-i", &device]);
            }
            System::Mac => {
                let device = format!("none:{audio}");
                add(&["-f", "avfoundation", "-i", &device]);
            }
        }
    }
    out
}

/// The FFmpeg arguments of a capture. `display` names the X11 screen, and
/// `preview` is a picture to keep rewriting with what is being captured.
pub fn args(
    system: System,
    s: &Settings,
    output: &Output,
    codec: &str,
    display: &str,
    preview: Option<&Path>,
) -> Result<Vec<OsString>> {
    if let Video::Region { width, height, .. } = s.video {
        if width < 16 || height < 16 {
            return Err(Error::msg("the region is too small"));
        }
    }
    let mut out: Vec<OsString> = inputs(system, s, display)
        .into_iter()
        .map(Into::into)
        .collect();
    let height = s.height.clamp(120, 2160) & !1;
    let sounds = s.sounds();
    let has_audio = !sounds.is_empty();
    let looks = picture_filters(s);
    let mut filter = format!("[0:v]{looks}scale=-2:{height}[v]");
    if !s.overlay.is_empty() {
        out.push("-i".into());
        out.push(crate::ffmpeg::arg_path(Path::new(&s.overlay)));
        let margin = height / 36;
        let (x, y) = (margin.to_string(), margin.to_string());
        let (right, bottom) = (format!("W-w-{margin}"), format!("H-h-{margin}"));
        let (x, y) = match s.corner {
            Corner::TopLeft => (x, y),
            Corner::TopRight => (right, y),
            Corner::BottomLeft => (x, bottom),
            Corner::BottomRight => (right, bottom),
        };
        // The picture comes after the screen and every sound.
        let index = 1 + sounds.len();
        filter = format!(
            "[0:v]{looks}scale=-2:{height}[base];[{index}:v]scale=-2:{}[over];\
             [base][over]overlay={x}:{y}[v]",
            height / 6
        );
    }
    let preview = preview.filter(|_| !matches!(output, Output::Picture(_)));
    if preview.is_some() {
        filter = format!("{filter};[v]split[v0][p0];[p0]fps=2,scale=-2:360[p]");
    }
    let main = if preview.is_some() { "[v0]" } else { "[v]" };
    // A single picture has no sound to connect the filter to.
    if has_audio && !matches!(output, Output::Picture(_)) {
        filter = format!("{filter};{}", sound_filter(&sounds));
    }
    let mut add = |parts: &[&str]| out.extend(parts.iter().map(OsString::from));
    add(&["-filter_complex", &filter, "-map", main]);
    if let Output::Picture(path) = output {
        add(&["-frames:v", "1", "-update", "1"]);
        out.push(crate::ffmpeg::arg_path(path));
        return Ok(out);
    }
    let rate = format!("{}k", s.bitrate.clamp(200, 50_000));
    let buffer = format!("{}k", s.bitrate.clamp(200, 50_000) * 2);
    let group = (s.fps.clamp(1, 120) * 2).to_string();
    add(&["-c:v", codec, "-pix_fmt", "yuv420p", "-b:v", &rate]);
    add(&["-maxrate", &rate, "-bufsize", &buffer, "-g", &group]);
    if codec == "libx264" {
        add(&["-preset", "veryfast"]);
    }
    if has_audio {
        add(&["-map", "[a]", "-c:a", "aac", "-b:a", "160k", "-ar", "48000"]);
    }
    match output {
        Output::File(path) => out.push(crate::ffmpeg::arg_path(path)),
        Output::Stream(url) => {
            add(&["-f", "flv"]);
            out.push(url.into());
        }
        Output::Picture(_) => {}
    }
    if let Some(path) = preview {
        // Written aside and renamed, so a reader never sees half a picture.
        let small = ["-map", "[p]", "-f", "image2", "-update", "1"];
        out.extend(small.into_iter().map(OsString::from));
        out.extend(["-atomic_writing".into(), "1".into()]);
        out.push(crate::ffmpeg::arg_path(path));
    }
    Ok(out)
}

#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct Stats {
    pub seconds: f64,
    pub frames: u64,
    pub fps: f32,
    pub dropped: u64,
}

impl Stats {
    /// Takes one `key=value` line of FFmpeg's progress report.
    fn read(&mut self, line: &str) {
        let Some((key, value)) = line.split_once('=') else {
            return;
        };
        let value = value.trim();
        match key {
            "frame" => self.frames = value.parse().unwrap_or(self.frames),
            "fps" => self.fps = value.parse().unwrap_or(self.fps),
            "drop_frames" => self.dropped = value.parse().unwrap_or(self.dropped),
            "out_time_us" => {
                if let Ok(us) = value.parse::<f64>() {
                    self.seconds = us / 1e6;
                }
            }
            _ => {}
        }
    }
}

/// A capture running in the background. Dropping it ends it properly.
pub struct Session {
    child: Child,
    input: Option<ChildStdin>,
    stats: Arc<Mutex<Stats>>,
    errors: Arc<Mutex<Vec<String>>>,
    readers: Vec<std::thread::JoinHandle<()>>,
    preview: Option<PathBuf>,
}

fn video_codec(stream: bool) -> Result<&'static str> {
    let mut cmd = crate::ffmpeg::command("ffmpeg");
    cmd.args(["-hide_banner", "-encoders"]);
    let out = cmd
        .output()
        .map_err(|e| Error::msg(format!("FFmpeg is not available: {e}")))?;
    if String::from_utf8_lossy(&out.stdout).contains("libx264") {
        Ok("libx264")
    } else if stream {
        Err(Error::msg("streaming needs an FFmpeg with libx264"))
    } else {
        Ok("mpeg4")
    }
}

fn display() -> String {
    std::env::var("DISPLAY").unwrap_or_else(|_| ":0".into())
}

/// Starts FFmpeg with these settings.
pub fn start(settings: &Settings, output: &Output) -> Result<Session> {
    let system = System::current()
        .ok_or_else(|| Error::msg("screen capture is not available on this system"))?;
    let codec = video_codec(matches!(output, Output::Stream(_)))?;
    static COUNT: AtomicU32 = AtomicU32::new(0);
    let preview = (!matches!(output, Output::Picture(_))).then(|| {
        std::env::temp_dir().join(format!(
            "pixel-live-view-{}-{}.jpg",
            std::process::id(),
            COUNT.fetch_add(1, Ordering::Relaxed)
        ))
    });
    let args = args(
        system,
        settings,
        output,
        codec,
        &display(),
        preview.as_deref(),
    )?;
    let secret = match output {
        Output::Stream(url) => url.rsplit('/').next().unwrap_or(url).to_owned(),
        _ => String::new(),
    };
    run(args, preview, secret)
}

/// The arguments that record only a sound device into `path`.
fn sound_args(system: System, device: &str, path: &Path) -> Vec<OsString> {
    let (format, input) = match system {
        System::Linux => ("pulse", device.to_owned()),
        System::Windows => ("dshow", format!("audio={device}")),
        System::Mac => ("avfoundation", format!("none:{device}")),
    };
    let mut out: Vec<OsString> = ["-thread_queue_size", "512", "-f", format, "-i", &input]
        .iter()
        .map(Into::into)
        .collect();
    out.push(crate::ffmpeg::arg_path(path));
    out
}

/// Records a microphone or other sound device into a sound file.
pub fn record_sound(device: &str, path: &Path) -> Result<Session> {
    let system =
        System::current().ok_or_else(|| Error::msg("recording is not available on this system"))?;
    run(sound_args(system, device, path), None, String::new())
}

fn run(args: Vec<OsString>, preview: Option<PathBuf>, secret: String) -> Result<Session> {
    let mut cmd = crate::ffmpeg::command("ffmpeg");
    cmd.args([
        "-hide_banner",
        "-v",
        "error",
        "-nostats",
        "-progress",
        "pipe:1",
        "-y",
    ])
    .args(args)
    .stdin(Stdio::piped())
    .stdout(Stdio::piped())
    .stderr(Stdio::piped());
    let mut child = cmd
        .spawn()
        .map_err(|e| Error::msg(format!("FFmpeg is not available: {e}")))?;
    let stats = Arc::new(Mutex::new(Stats::default()));
    let errors = Arc::new(Mutex::new(Vec::new()));
    let mut readers = Vec::new();
    if let Some(out) = child.stdout.take() {
        let stats = stats.clone();
        readers.push(std::thread::spawn(move || {
            for line in BufReader::new(out).lines().map_while(std::io::Result::ok) {
                if let Ok(mut s) = stats.lock() {
                    s.read(&line);
                }
            }
        }));
    }
    if let Some(err) = child.stderr.take() {
        let errors = errors.clone();
        readers.push(std::thread::spawn(move || {
            for line in BufReader::new(err).lines().map_while(std::io::Result::ok) {
                if let Ok(mut lines) = errors.lock() {
                    // The key never reaches a message or a screenshot.
                    let line = if secret.is_empty() {
                        line
                    } else {
                        line.replace(&secret, "•••")
                    };
                    lines.push(line);
                    if lines.len() > 4 {
                        lines.remove(0);
                    }
                }
            }
        }));
    }
    Ok(Session {
        input: child.stdin.take(),
        child,
        stats,
        errors,
        readers,
        preview,
    })
}

impl Session {
    /// The picture being rewritten while the capture runs.
    pub fn preview(&self) -> Option<&Path> {
        self.preview.as_deref()
    }

    pub fn stats(&self) -> Stats {
        self.stats.lock().map(|s| *s).unwrap_or_default()
    }

    /// Asks FFmpeg to finish the file or stream; `poll` reports when it has.
    pub fn stop(&mut self) {
        if let Some(mut input) = self.input.take() {
            let _ = input.write_all(b"q\n");
        }
    }

    pub fn stopping(&self) -> bool {
        self.input.is_none()
    }

    /// `None` while running, then how it ended.
    pub fn poll(&mut self) -> Option<Result<()>> {
        let status = match self.child.try_wait() {
            Ok(None) => return None,
            Ok(Some(status)) => status,
            Err(e) => return Some(Err(e.into())),
        };
        for reader in self.readers.drain(..) {
            let _ = reader.join();
        }
        Some(if status.success() {
            Ok(())
        } else {
            let text = self
                .errors
                .lock()
                .map(|l| l.join(" | "))
                .unwrap_or_default();
            Err(Error::msg(format!("FFmpeg failed: {text}")))
        })
    }
}

impl Drop for Session {
    fn drop(&mut self) {
        self.stop();
        for _ in 0..100 {
            if !matches!(self.child.try_wait(), Ok(None)) {
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(50));
        }
        let _ = self.child.kill();
        let _ = self.child.wait();
        if let Some(path) = &self.preview {
            let _ = std::fs::remove_file(path);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn text(args: Vec<OsString>) -> String {
        args.iter()
            .map(|a| a.to_string_lossy())
            .collect::<Vec<_>>()
            .join(" ")
    }

    #[test]
    fn picture_filters_only_when_changed() {
        let mut s = Settings::default();
        assert_eq!(picture_filters(&s), "");
        s.mirror = true;
        s.brightness = 25;
        s.saturation = 0;
        assert_eq!(
            picture_filters(&s),
            "hflip,lutyuv=y='clip((val-128)*1.00+128+(32),0,255)',hue=s=0.00,"
        );
    }

    #[test]
    fn sound_only_arguments() {
        let file = Path::new("-a.wav");
        assert_eq!(
            text(sound_args(System::Windows, "Mic", file)),
            "-thread_queue_size 512 -f dshow -i audio=Mic ./-a.wav"
        );
    }

    #[test]
    fn arguments_follow_the_system() {
        let mut s = Settings {
            audio: "Mic".into(),
            overlay: "-logo.png".into(),
            ..Settings::default()
        };
        let file = Output::File("a.mkv".into());
        let linux = text(args(System::Linux, &s, &file, "libx264", ":1", None).unwrap());
        assert!(linux.contains("-f x11grab -framerate 30 -i :1"), "{linux}");
        assert!(linux.contains("-f pulse -i Mic"));
        assert!(linux.contains("[2:v]scale=-2:120[over]"));
        // A file name is never read as an option.
        assert!(linux.contains("-i ./-logo.png"), "{linux}");
        let windows = text(args(System::Windows, &s, &file, "libx264", "", None).unwrap());
        assert!(windows.contains("gdigrab") && windows.contains("audio=Mic"));
        // Two sounds are mixed, and the picture moves one input along.
        s.desktop = "Mon".into();
        s.volume = 50;
        let both = text(args(System::Linux, &s, &file, "libx264", ":1", None).unwrap());
        assert!(both.contains("-f pulse -i Mon"), "{both}");
        assert!(both.contains("[1:a]volume=0.50[a1];[2:a]volume=1.00[a2];[a1][a2]amix"));
        assert!(both.contains("[3:v]scale=-2:120[over]") && both.contains("-map [a]"));
        let picture = Output::Picture("p.png".into());
        let still = text(args(System::Linux, &s, &picture, "libx264", ":1", None).unwrap());
        assert!(!still.contains("volume"), "{still}");
        s.video = Video::Region {
            x: 1,
            y: 2,
            width: 4,
            height: 300,
        };
        assert!(args(System::Linux, &s, &file, "libx264", ":0", None).is_err());
    }

    #[test]
    fn stream_addresses_and_progress() {
        assert_eq!(
            stream_url("rtmp://host/live/", " k1 ").unwrap(),
            "rtmp://host/live/k1"
        );
        assert!(stream_url("http://host", "k").is_err());
        assert!(stream_url("rtmp://host", " ").is_err());
        let mut stats = Stats::default();
        for line in [
            "frame=90",
            "fps=29.9",
            "out_time_us=3000000",
            "drop_frames=2",
            "x",
        ] {
            stats.read(line);
        }
        assert_eq!((stats.frames, stats.seconds, stats.dropped), (90, 3.0, 2));
    }

    #[test]
    fn device_lists_are_read() {
        let windows = "[dshow @ 1] DirectShow video devices\n[dshow @ 1]  \"Cam\"\n\
            [dshow @ 1]     Alternative name \"@device_x\"\n[dshow @ 1] DirectShow audio devices\n\
            [dshow @ 1]  \"Mic\"\n";
        assert_eq!(dshow_devices(windows, DeviceKind::Camera)[0].id, "Cam");
        assert_eq!(dshow_devices(windows, DeviceKind::Sound).len(), 1);
        let newer = "[in#0 @ 1] \"Cam 2\" (video)\n[in#0 @ 1] \"Stereo Mix\" (audio)\n";
        assert_eq!(dshow_devices(newer, DeviceKind::Sound)[0].id, "Stereo Mix");
        let mac = "[AVFoundation indev @ 1] AVFoundation video devices:\n\
            [AVFoundation indev @ 1] [0] FaceTime HD Camera\n\
            [AVFoundation indev @ 1] AVFoundation audio devices:\n\
            [AVFoundation indev @ 1] [1] BlackHole 2ch\n";
        let sound = avfoundation_devices(mac, DeviceKind::Sound);
        assert_eq!(
            (sound[0].id.as_str(), sound[0].name.as_str()),
            ("1", "BlackHole 2ch")
        );
        assert_eq!(avfoundation_devices(mac, DeviceKind::Camera).len(), 1);
        let pulse = "0\talsa_output.monitor\tmodule\ts16le\tIDLE\n1\tmic\tmodule\n";
        assert_eq!(pulse_sources(pulse)[1].id, "mic");
    }
}
