//! How each kind of installation replaces itself.

use pixel_core::{Error, Result};
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Install {
    /// Windows or Linux program in a folder the user can write to.
    Portable(PathBuf),
    AppImage(PathBuf),
    /// Installed system-wide from a `.deb` or `.rpm`.
    LinuxPackage {
        rpm: bool,
    },
    MacBundle(PathBuf),
    Android,
    /// Cannot replace itself (iOS, developer builds in unusual places).
    Manual,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Outcome {
    /// Replaced; restarting runs the new version from this path.
    Restart(PathBuf),
    /// The system takes over (Android installer, package manager).
    HandedOff(String),
}

fn arch_label() -> &'static str {
    if cfg!(target_arch = "aarch64") {
        "arm64"
    } else {
        "x64"
    }
}

fn writable(dir: &Path) -> bool {
    let probe = dir.join(".pixel-write-test");
    let ok = std::fs::write(&probe, b"").is_ok();
    let _ = std::fs::remove_file(probe);
    ok
}

impl Install {
    pub fn detect() -> Self {
        use pixel_platform::Os;
        let exe = std::env::current_exe().ok();
        match pixel_platform::os() {
            Os::Android => Install::Android,
            Os::Linux => {
                if let Some(image) = std::env::var_os("APPIMAGE") {
                    return Install::AppImage(image.into());
                }
                match exe {
                    Some(e) if e.starts_with("/usr") => Install::LinuxPackage {
                        rpm: !Path::new("/etc/debian_version").exists(),
                    },
                    Some(e) if e.parent().is_some_and(writable) => Install::Portable(e),
                    _ => Install::Manual,
                }
            }
            Os::Windows => match exe {
                Some(e) if e.parent().is_some_and(writable) => Install::Portable(e),
                _ => Install::Manual,
            },
            Os::MacOs => exe
                .as_deref()
                .and_then(|e| {
                    e.ancestors()
                        .find(|a| a.extension().is_some_and(|x| x == "app"))
                })
                .filter(|app| app.parent().is_some_and(writable))
                .map_or(Install::Manual, |app| Install::MacBundle(app.to_path_buf())),
            Os::Ios | Os::Other => Install::Manual,
        }
    }

    /// Ending of the release file this installation needs.
    pub fn suffix(&self) -> Option<String> {
        let arch = arch_label();
        Some(match self {
            Install::Portable(_) if cfg!(windows) => format!("-Windows-{arch}.zip"),
            Install::Portable(_) => format!("-Linux-{arch}.zip"),
            Install::AppImage(_) => format!("-Linux-{arch}.AppImage"),
            Install::LinuxPackage { rpm: false } => format!("-Linux-{arch}.deb"),
            Install::LinuxPackage { rpm: true } => format!("-Linux-{arch}.rpm"),
            Install::MacBundle(_) => format!("-macOS-{arch}.app.zip"),
            Install::Android => "-Android-arm64.apk".into(),
            Install::Manual => return None,
        })
    }

    pub(crate) fn apply(&self, package: &Path) -> Result<Outcome> {
        match self {
            Install::Portable(exe) => {
                let name = exe
                    .file_name()
                    .ok_or_else(|| Error::msg("no program name"))?;
                let data = read_from_zip(package, &name.to_string_lossy())?;
                replace_file(exe, &data)?;
                Ok(Outcome::Restart(exe.clone()))
            }
            Install::AppImage(image) => {
                replace_file(image, &std::fs::read(package)?)?;
                Ok(Outcome::Restart(image.clone()))
            }
            Install::LinuxPackage { .. } => {
                std::process::Command::new("xdg-open")
                    .arg(package)
                    .spawn()?;
                Ok(Outcome::HandedOff(format!(
                    "Finish the installation in your package installer: {}",
                    package.display()
                )))
            }
            Install::MacBundle(app) => {
                replace_bundle(app, package)?;
                let exe = std::env::current_exe()?;
                Ok(Outcome::Restart(exe))
            }
            Install::Android => {
                // The activity watches this exact name and opens the system installer.
                std::fs::rename(package, work_dir()?.join("install.apk"))?;
                Ok(Outcome::HandedOff(
                    "Confirm the installation in the Android window.".into(),
                ))
            }
            Install::Manual => Err(Error::msg("this installation cannot update itself")),
        }
    }
}

pub(crate) fn work_dir() -> Result<PathBuf> {
    let dir = if pixel_platform::os() == pixel_platform::Os::Android {
        pixel_platform::user_dir().join("update")
    } else {
        pixel_platform::config_dir().join("update")
    };
    std::fs::create_dir_all(&dir)?;
    Ok(dir)
}

fn read_from_zip(package: &Path, name: &str) -> Result<Vec<u8>> {
    let fail = |e: zip::result::ZipError| Error::msg(format!("bad package: {e}"));
    let mut zip = zip::ZipArchive::new(std::fs::File::open(package)?).map_err(fail)?;
    let mut entry = zip.by_name(name).map_err(fail)?;
    let mut data = Vec::new();
    std::io::Read::read_to_end(&mut entry, &mut data)?;
    Ok(data)
}

fn sibling(path: &Path, extra: &str) -> PathBuf {
    let mut name = path.as_os_str().to_owned();
    name.push(extra);
    name.into()
}

/// Swaps in the new program. A running executable can be renamed on every desktop system.
fn replace_file(target: &Path, data: &[u8]) -> Result<()> {
    let new = sibling(target, ".new");
    let old = sibling(target, ".old");
    std::fs::write(&new, data)?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(&new, std::fs::Permissions::from_mode(0o755))?;
    }
    let _ = std::fs::remove_file(&old);
    std::fs::rename(target, &old)?;
    if let Err(e) = std::fs::rename(&new, target) {
        std::fs::rename(&old, target)?;
        return Err(e.into());
    }
    Ok(())
}

fn replace_bundle(app: &Path, package: &Path) -> Result<()> {
    let fail = |e: zip::result::ZipError| Error::msg(format!("bad package: {e}"));
    let staging = sibling(app, ".new");
    let _ = std::fs::remove_dir_all(&staging);
    zip::ZipArchive::new(std::fs::File::open(package)?)
        .map_err(fail)?
        .extract(&staging)
        .map_err(fail)?;
    let fresh = std::fs::read_dir(&staging)?
        .flatten()
        .map(|e| e.path())
        .find(|p| p.extension().is_some_and(|x| x == "app"))
        .ok_or_else(|| Error::msg("the package has no application"))?;
    let old = sibling(app, ".old");
    let _ = std::fs::remove_dir_all(&old);
    std::fs::rename(app, &old)?;
    if let Err(e) = std::fs::rename(&fresh, app) {
        std::fs::rename(&old, app)?;
        return Err(e.into());
    }
    let _ = std::fs::remove_dir_all(&staging);
    Ok(())
}

/// Removes leftovers of a previous update. Called at startup.
pub fn cleanup() {
    match Install::detect() {
        Install::Portable(p) | Install::AppImage(p) => {
            let _ = std::fs::remove_file(sibling(&p, ".old"));
        }
        Install::MacBundle(p) => {
            let _ = std::fs::remove_dir_all(sibling(&p, ".old"));
        }
        _ => {}
    }
}

/// Starts the new version; the caller then closes the window.
pub fn restart(program: &Path) -> Result<()> {
    std::process::Command::new(program).spawn()?;
    Ok(())
}

#[cfg(all(test, unix))]
mod tests {
    use super::*;
    use std::io::Write;

    #[test]
    fn portable_update_replaces_the_program() {
        let dir = std::env::temp_dir().join(format!("pixel-update-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let exe = dir.join("pixel-draw");
        std::fs::write(&exe, "old").unwrap();
        let package = dir.join("p.zip");
        let mut zip = zip::ZipWriter::new(std::fs::File::create(&package).unwrap());
        zip.start_file("pixel-draw", zip::write::SimpleFileOptions::default())
            .unwrap();
        zip.write_all(b"new").unwrap();
        zip.finish().unwrap();
        let outcome = Install::Portable(exe.clone()).apply(&package).unwrap();
        assert_eq!(outcome, Outcome::Restart(exe.clone()));
        assert_eq!(std::fs::read_to_string(&exe).unwrap(), "new");
        assert_eq!(
            std::fs::read_to_string(sibling(&exe, ".old")).unwrap(),
            "old"
        );
        std::fs::remove_dir_all(dir).unwrap();
    }
}
