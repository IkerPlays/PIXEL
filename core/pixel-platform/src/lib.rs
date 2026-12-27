//! Platform detection and per-platform directories.

use std::path::PathBuf;
use std::sync::OnceLock;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Os {
    Windows,
    Linux,
    MacOs,
    Android,
    Ios,
    Other,
}

pub fn os() -> Os {
    if cfg!(target_os = "windows") {
        Os::Windows
    } else if cfg!(target_os = "android") {
        Os::Android
    } else if cfg!(target_os = "ios") {
        Os::Ios
    } else if cfg!(target_os = "macos") {
        Os::MacOs
    } else if cfg!(target_os = "linux") {
        Os::Linux
    } else {
        Os::Other
    }
}

pub fn arch() -> &'static str {
    std::env::consts::ARCH
}

pub fn is_mobile() -> bool {
    matches!(os(), Os::Android | Os::Ios)
}

pub fn cpu_count() -> usize {
    std::thread::available_parallelism().map_or(1, |n| n.get())
}

static SANDBOX_DIR: OnceLock<PathBuf> = OnceLock::new();

/// Android has no HOME; the activity passes its private storage directory here at startup.
pub fn set_sandbox_dir(path: PathBuf) {
    let _ = SANDBOX_DIR.set(path);
}

fn env_dir(name: &str) -> Option<PathBuf> {
    std::env::var_os(name)
        .filter(|v| !v.is_empty())
        .map(PathBuf::from)
}

/// Directory where the user's files live (start folder of file browsers).
pub fn user_dir() -> PathBuf {
    if let Some(dir) = SANDBOX_DIR.get() {
        return dir.clone();
    }
    let home = env_dir("HOME").or_else(|| env_dir("USERPROFILE"));
    match (os(), home) {
        // On iOS only the Documents folder of the app container is user visible.
        (Os::Ios, Some(home)) => home.join("Documents"),
        (_, Some(home)) => home,
        (_, None) => PathBuf::from("."),
    }
}

/// Directory for preferences, plugins and other PIXEL data. `PIXEL_HOME` overrides it.
pub fn config_dir() -> PathBuf {
    if let Some(dir) = env_dir("PIXEL_HOME") {
        return dir;
    }
    if let Some(dir) = SANDBOX_DIR.get() {
        return dir.join("pixel");
    }
    match os() {
        Os::Windows => env_dir("APPDATA").unwrap_or_else(user_dir).join("PIXEL"),
        Os::MacOs | Os::Ios => env_dir("HOME")
            .unwrap_or_else(user_dir)
            .join("Library/Application Support/PIXEL"),
        _ => env_dir("XDG_CONFIG_HOME")
            .unwrap_or_else(|| user_dir().join(".config"))
            .join("pixel"),
    }
}
