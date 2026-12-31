//! Talks to the Android activity through small files, so that no JNI code is needed.
//! Native code writes requests; `PixelActivity` answers in the same folder.

use std::path::{Path, PathBuf};

fn dir() -> PathBuf {
    pixel_platform::config_dir().with_file_name("bridge")
}

fn request(name: &str, text: &str) {
    let dir = dir();
    let result = std::fs::create_dir_all(&dir).and_then(|()| {
        let part = dir.join(format!("{name}.part"));
        std::fs::write(&part, text)?;
        // The activity watches for renames, so it never reads a half-written file.
        std::fs::rename(part, dir.join(name))
    });
    if let Err(e) = result {
        log::error!("cannot talk to Android: {e}");
    }
}

/// Opens the system file picker.
pub(crate) fn pick(many: bool) {
    let _ = std::fs::remove_file(dir().join("picked"));
    request("pick", if many { "many" } else { "one" });
}

/// The copies of the picked files, once the user has chosen. Empty when cancelled.
pub(crate) fn picked() -> Option<Vec<PathBuf>> {
    let file = dir().join("picked");
    let text = std::fs::read_to_string(&file).ok()?;
    let _ = std::fs::remove_file(file);
    Some(text.lines().map(PathBuf::from).collect())
}

/// Files another application asked to open.
pub(crate) fn opened() -> Vec<PathBuf> {
    let file = dir().join("opened");
    let Ok(text) = std::fs::read_to_string(&file) else {
        return Vec::new();
    };
    let _ = std::fs::remove_file(file);
    text.lines().map(PathBuf::from).collect()
}

/// Hands the capture service a request.
pub(crate) fn capture(text: &str) {
    request("capture", text);
}

/// The last report of the capture service and how long ago it was written.
pub(crate) fn capture_status() -> Option<(String, std::time::Duration)> {
    let file = dir().join("capture-status");
    let age = std::fs::metadata(&file).ok()?.modified().ok()?.elapsed();
    let text = std::fs::read_to_string(file).ok()?;
    Some((text, age.unwrap_or_default()))
}

/// Drops the report of an earlier capture.
pub(crate) fn forget_capture() {
    let _ = std::fs::remove_file(dir().join("capture-status"));
}

/// Copies a saved file to the public Downloads folder.
pub(crate) fn publish(path: &Path) {
    request("publish", &path.to_string_lossy());
}

/// Space taken by the status and navigation bars, in physical pixels: left, top, right, bottom.
pub(crate) fn insets() -> Option<[f32; 4]> {
    let text = std::fs::read_to_string(dir().join("insets")).ok()?;
    let mut values = text.split_whitespace().map(str::parse::<f32>);
    let mut next = || values.next()?.ok();
    Some([next()?, next()?, next()?, next()?])
}

/// Folder of the native libraries, where the bundled programs are.
#[cfg(target_os = "android")]
pub(crate) fn library_dir() -> Option<PathBuf> {
    let text = std::fs::read_to_string(dir().join("libdir")).ok()?;
    Some(PathBuf::from(text.trim()))
}
