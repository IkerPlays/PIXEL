//! Self-updater: finds newer GitHub releases, downloads the package for this
//! installation, verifies its SHA-256 and installs it.

mod install;

pub use install::{cleanup, restart, Install, Outcome};

use pixel_core::{Error, Result};
use serde::Deserialize;
use sha2::{Digest, Sha256};
use std::io::{Read, Write};
use std::path::Path;
use std::time::Duration;

pub const REPOSITORY: &str = "IkerPlays/PIXEL";
pub const CHECKSUMS: &str = "SHA256SUMS";
const MAX_DOWNLOAD: u64 = 1 << 30;
/// The list of releases names every file of each one, so it runs to many megabytes.
const MAX_ANSWER: u64 = 64 << 20;

#[derive(Debug, Clone, Deserialize)]
pub struct Asset {
    pub name: String,
    pub browser_download_url: String,
    #[serde(default)]
    pub size: u64,
}

#[derive(Debug, Clone, Deserialize)]
pub struct Release {
    pub tag_name: String,
    #[serde(default)]
    pub html_url: String,
    #[serde(default)]
    pub draft: bool,
    #[serde(default)]
    pub prerelease: bool,
    #[serde(default)]
    pub assets: Vec<Asset>,
}

/// An update that can be offered to the user.
#[derive(Debug, Clone)]
pub struct Update {
    pub version: semver::Version,
    pub page: String,
    /// `None` when this installation cannot replace itself (the page is opened instead).
    pub package: Option<Asset>,
    checksums: Option<Asset>,
    pub install: Install,
}

fn channel(v: &semver::Version) -> &str {
    v.pre.as_str().split('.').next().unwrap_or("")
}

/// A build follows its own channel plus stable releases.
fn eligible(current: &semver::Version, candidate: &semver::Version, include_pre: bool) -> bool {
    if candidate <= current {
        return false;
    }
    if candidate.pre.is_empty() {
        return true;
    }
    let mine = channel(current);
    if mine.is_empty() {
        include_pre
    } else {
        channel(candidate) == mine
    }
}

/// Newest eligible release that carries a package for this installation.
/// `app` is the artifact name of the application, e.g. `Draw`.
pub fn select(
    releases: &[Release],
    app: &str,
    current: &semver::Version,
    include_pre: bool,
    install: &Install,
) -> Option<Update> {
    releases
        .iter()
        .filter(|r| !r.draft)
        .filter_map(|r| {
            let version = semver::Version::parse(r.tag_name.trim_start_matches('v')).ok()?;
            if !eligible(current, &version, include_pre) {
                return None;
            }
            let prefix = format!("PIXEL-{app}-");
            let package = install.suffix().and_then(|suffix| {
                r.assets
                    .iter()
                    .find(|a| a.name.starts_with(&prefix) && a.name.ends_with(&suffix))
                    .cloned()
            });
            if install.suffix().is_some() && package.is_none() {
                return None;
            }
            Some(Update {
                version,
                page: r.html_url.clone(),
                package,
                checksums: r.assets.iter().find(|a| a.name == CHECKSUMS).cloned(),
                install: install.clone(),
            })
        })
        .max_by(|a, b| a.version.cmp(&b.version))
}

/// Debug builds may point the updater at a local test server.
fn api_base() -> String {
    #[cfg(debug_assertions)]
    if let Ok(base) = std::env::var("PIXEL_UPDATE_API") {
        return base;
    }
    "https://api.github.com".into()
}

fn agent() -> ureq::Agent {
    // rustls prefers aws-lc for post-quantum support, but it needs extra build tools
    // on Windows ARM64, Android and iOS.
    #[allow(deprecated)]
    let provider = std::sync::Arc::new(rustls::crypto::ring::default_provider());
    let tls = ureq::tls::TlsConfig::builder()
        .unversioned_rustls_crypto_provider(provider)
        .build();
    ureq::Agent::config_builder()
        .tls_config(tls)
        .https_only(!cfg!(debug_assertions))
        .timeout_global(Some(Duration::from_secs(900)))
        .user_agent("pixel-updater")
        .build()
        .new_agent()
}

fn net(e: ureq::Error) -> Error {
    Error::msg(format!("update server: {e}"))
}

fn fetch_text(url: &str) -> Result<String> {
    agent()
        .get(url)
        .call()
        .map_err(net)?
        .body_mut()
        .with_config()
        .limit(MAX_ANSWER)
        .read_to_string()
        .map_err(net)
}

/// Asks GitHub for a newer version.
pub fn check(app: &str, current: &str, include_pre: bool) -> Result<Option<Update>> {
    let current = semver::Version::parse(current)
        .map_err(|e| Error::msg(format!("invalid version {current}: {e}")))?;
    let url = format!("{}/repos/{REPOSITORY}/releases?per_page=30", api_base());
    let releases: Vec<Release> = serde_json::from_str(&fetch_text(&url)?)
        .map_err(|e| Error::msg(format!("unexpected answer from the update server: {e}")))?;
    Ok(select(
        &releases,
        app,
        &current,
        include_pre,
        &Install::detect(),
    ))
}

/// The hash listed for `name` in a `SHA256SUMS` file.
pub fn expected_hash(sums: &str, name: &str) -> Option<String> {
    sums.lines().find_map(|line| {
        let (hash, file) = line.split_once(char::is_whitespace)?;
        (file.trim().trim_start_matches('*') == name && hash.len() == 64)
            .then(|| hash.to_ascii_lowercase())
    })
}

fn download(url: &str, to: &Path, progress: &mut dyn FnMut(u64)) -> Result<String> {
    let mut response = agent().get(url).call().map_err(net)?;
    let mut reader = response
        .body_mut()
        .with_config()
        .limit(MAX_DOWNLOAD)
        .reader();
    let mut file = std::fs::File::create(to)?;
    let mut hash = Sha256::new();
    let mut buffer = vec![0; 64 * 1024];
    let mut total = 0;
    loop {
        let n = reader.read(&mut buffer)?;
        if n == 0 {
            break;
        }
        hash.update(&buffer[..n]);
        file.write_all(&buffer[..n])?;
        total += n as u64;
        progress(total);
    }
    file.sync_all()?;
    Ok(hash.finalize().iter().map(|b| format!("{b:02x}")).collect())
}

/// Downloads, verifies and installs. Nothing is changed if verification fails.
pub fn apply(update: &Update, progress: &mut dyn FnMut(u64)) -> Result<Outcome> {
    let package = update
        .package
        .as_ref()
        .ok_or_else(|| Error::msg("this installation cannot update itself"))?;
    if package.name.contains(['/', '\\']) {
        return Err(Error::msg("invalid package name"));
    }
    let sums = update
        .checksums
        .as_ref()
        .ok_or_else(|| Error::msg("the release has no checksums; not installing"))?;
    let expected = expected_hash(&fetch_text(&sums.browser_download_url)?, &package.name)
        .ok_or_else(|| Error::msg("the package is not listed in SHA256SUMS"))?;
    let dir = install::work_dir()?;
    let part = dir.join(format!("{}.part", package.name));
    let actual = download(&package.browser_download_url, &part, progress)?;
    if actual != expected {
        let _ = std::fs::remove_file(&part);
        return Err(Error::msg("checksum mismatch: the download was discarded"));
    }
    let file = dir.join(&package.name);
    std::fs::rename(&part, &file)?;
    update.install.apply(&file)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn release(tag: &str, names: &[&str]) -> Release {
        Release {
            tag_name: tag.into(),
            html_url: String::new(),
            draft: false,
            prerelease: tag.contains('-'),
            assets: names
                .iter()
                .map(|n| Asset {
                    name: (*n).into(),
                    browser_download_url: format!("https://x/{n}"),
                    size: 1,
                })
                .collect(),
        }
    }

    #[test]
    fn selects_newest_matching_package_of_the_channel() {
        let install = Install::Android;
        let name = |v: &str| format!("PIXEL-Draw-{v}-Android-arm64.apk");
        let releases: Vec<Release> = ["0.1.0-dev.3", "0.1.0-dev.11", "0.1.0-nightly.20270101"]
            .iter()
            .map(|v| release(&format!("v{v}"), &[&name(v), CHECKSUMS]))
            .chain([release(
                "v0.1.0-dev.99",
                &["PIXEL-Audio-x-Android-arm64.apk"],
            )])
            .collect();
        let current = semver::Version::parse("0.1.0-dev.3").unwrap();
        // The arm64 name is what this test expects on every host.
        let found = select(&releases, "Draw", &current, false, &install);
        if cfg!(target_arch = "aarch64") {
            assert_eq!(found.unwrap().version.to_string(), "0.1.0-dev.11");
        }
        let stable = semver::Version::parse("0.2.0").unwrap();
        assert!(select(&releases, "Draw", &stable, true, &Install::Manual).is_none());
        let page_only = select(&releases, "Draw", &current, false, &Install::Manual).unwrap();
        assert_eq!(page_only.version.to_string(), "0.1.0-dev.99");
    }

    #[test]
    fn channels_and_versions() {
        let v = |s| semver::Version::parse(s).unwrap();
        assert!(eligible(&v("0.1.0-dev"), &v("0.1.0-dev.1"), false));
        assert!(eligible(&v("0.1.0-dev.9"), &v("0.1.0-dev.10"), false));
        assert!(!eligible(
            &v("0.1.0-dev.9"),
            &v("0.1.0-nightly.20270101"),
            false
        ));
        assert!(eligible(&v("0.1.0-dev.9"), &v("0.1.0"), false));
        assert!(!eligible(&v("0.1.0"), &v("0.2.0-dev.1"), false));
        assert!(!eligible(&v("0.2.0"), &v("0.1.0"), true));
    }

    #[test]
    fn reads_long_release_lists() {
        let server = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let url = format!("http://{}/", server.local_addr().unwrap());
        // More than the 10 MB the HTTP library accepts by default.
        let size = 20 << 20;
        let answer = std::thread::spawn(move || {
            let (mut stream, _) = server.accept().unwrap();
            let _ = stream.read(&mut [0; 4096]).unwrap();
            let head = format!("HTTP/1.1 200 OK\r\nContent-Length: {size}\r\n\r\n");
            stream.write_all(head.as_bytes()).unwrap();
            stream.write_all(&vec![b' '; size]).unwrap();
        });
        assert_eq!(fetch_text(&url).unwrap().len(), size);
        answer.join().unwrap();
    }

    #[test]
    fn reads_checksum_files() {
        let hash = "A".repeat(64);
        let sums = format!("{hash}  PIXEL-a.zip\n");
        assert_eq!(expected_hash(&sums, "PIXEL-a.zip"), Some("a".repeat(64)));
        assert_eq!(expected_hash(&sums, "PIXEL-b.zip"), None);
    }
}
