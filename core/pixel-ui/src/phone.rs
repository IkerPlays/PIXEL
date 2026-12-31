//! Screen capture on Android, which a native service does for the application.
//! The two talk through small files, as the rest of the activity bridge does.

use std::time::Duration;

/// What the capture service is doing.
#[derive(Debug, Clone, Default, PartialEq)]
pub enum Capture {
    #[default]
    Idle,
    Starting,
    Recording(u64),
    Streaming(u64),
    Paused(u64),
    /// The person has to allow floating windows and try again.
    NeedsOverlay,
    /// Finished; the path of the recording, empty if there is none.
    Done(String),
    Failed(String),
}

impl Capture {
    pub fn busy(&self) -> bool {
        matches!(
            self,
            Self::Starting | Self::Recording(_) | Self::Streaming(_) | Self::Paused(_)
        )
    }
}

/// True where the capture service exists.
pub const fn capture_supported() -> bool {
    cfg!(target_os = "android")
}

/// Asks to capture; Android then asks the person for permission.
pub fn capture_start(options: &[(&str, String)]) {
    crate::bridge::forget_capture();
    crate::bridge::capture(&request("start", options));
}

pub fn capture_stop() {
    crate::bridge::capture(&request("stop", &[]));
}

/// Pauses a recording, or goes on with it.
pub fn capture_pause() {
    crate::bridge::capture(&request("pause", &[]));
}

pub fn capture_state() -> Capture {
    match crate::bridge::capture_status() {
        Some((text, age)) => read(&text, age),
        None => Capture::Idle,
    }
}

fn request(action: &str, options: &[(&str, String)]) -> String {
    let mut out = format!("action={action}\n");
    for (key, value) in options {
        // One option per line: a value cannot add more.
        let value = value.replace(['\n', '\r'], " ");
        out.push_str(&format!("{key}={value}\n"));
    }
    out
}

/// `age` is how long ago the service wrote `text`.
fn read(text: &str, age: Duration) -> Capture {
    let mut lines = text.lines();
    let state = lines.next().unwrap_or_default();
    let seconds = lines.next().and_then(|s| s.parse().ok()).unwrap_or(0);
    let message = lines.next().unwrap_or_default().to_owned();
    // A service that was killed leaves its last report behind.
    let alive = age < Duration::from_secs(10);
    match state {
        "starting" | "connecting" if age < Duration::from_secs(60) => Capture::Starting,
        "recording" if alive => Capture::Recording(seconds),
        "streaming" if alive => Capture::Streaming(seconds),
        "paused" if alive => Capture::Paused(seconds),
        "overlay" => Capture::NeedsOverlay,
        "done" => Capture::Done(message),
        "error" => Capture::Failed(message),
        _ => Capture::Idle,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_what_the_service_reports() {
        let now = Duration::from_secs(1);
        assert_eq!(read("recording\n65\n", now), Capture::Recording(65));
        assert_eq!(
            read("done\n3\nMovies/PIXEL/a.mp4", now),
            Capture::Done("Movies/PIXEL/a.mp4".into())
        );
        assert_eq!(read("error\n0\nno", now), Capture::Failed("no".into()));
        assert_eq!(read("", now), Capture::Idle);
        let old = Duration::from_secs(30);
        assert_eq!(read("recording\n65\n", old), Capture::Idle);
        assert_eq!(read("connecting\n0\n", old), Capture::Starting);
    }

    #[test]
    fn a_value_cannot_add_options() {
        let text = request("start", &[("url", "rtmp://a/b\nmic=1".into())]);
        assert_eq!(text, "action=start\nurl=rtmp://a/b mic=1\n");
    }
}
