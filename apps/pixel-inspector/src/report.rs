//! Everything that can be told about one file.

use crate::psd;
use pixel_core::{Error, Result};
use pixel_media::{ffmpeg, kind_of, MediaKind};
use pixel_project::Project;
use sha2::{Digest, Sha256};
use std::fmt::Write;
use std::io::{BufReader, Read};
use std::path::{Path, PathBuf};

/// Bytes shown in the preview.
const PREVIEW: usize = 4096;
/// Projects above this are not opened to list their contents.
const MAX_PROJECT: u64 = 512 << 20;
/// Where the description of a Photoshop file is looked for.
const MAX_PSD_HEAD: u64 = 32 << 20;

fn channels_text(count: u16, bits: u16) -> String {
    format!("{count} · {bits} bit")
}

#[derive(Debug, Clone, PartialEq)]
pub struct Section {
    pub title: &'static str,
    /// Label and value. Labels of metadata and project entries are file data.
    pub rows: Vec<(String, String)>,
    /// Whether the labels are ours, and so translated.
    pub translated: bool,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Report {
    pub path: PathBuf,
    pub sections: Vec<Section>,
    /// The first bytes, as text or as a hex dump.
    pub preview: String,
    /// The extension does not match what the content is.
    pub misnamed: Option<&'static str>,
}

/// The format told by the first bytes, and the extensions it usually has.
pub fn sniff(head: &[u8]) -> Option<(&'static str, &'static [&'static str])> {
    let at = |offset: usize, magic: &[u8]| head.get(offset..offset + magic.len()) == Some(magic);
    Some(match () {
        () if at(0, b"\x89PNG\r\n\x1a\n") => ("PNG", &["png"]),
        () if at(0, b"\xff\xd8\xff") => ("JPEG", &["jpg", "jpeg"]),
        () if at(0, b"GIF87a") || at(0, b"GIF89a") => ("GIF", &["gif"]),
        () if at(0, b"RIFF") && at(8, b"WEBP") => ("WebP", &["webp"]),
        () if at(0, b"RIFF") && at(8, b"WAVE") => ("WAV", &["wav"]),
        () if at(0, b"RIFF") && at(8, b"AVI ") => ("AVI", &["avi"]),
        () if at(4, b"ftyp") => (
            "MP4 / QuickTime",
            &["mp4", "mov", "m4a", "m4v", "heic", "avif"],
        ),
        () if at(0, b"\x1aE\xdf\xa3") => ("Matroska / WebM", &["mkv", "webm"]),
        () if at(0, b"OggS") => ("Ogg", &["ogg", "oga", "ogv", "opus"]),
        () if at(0, b"fLaC") => ("FLAC", &["flac"]),
        () if at(0, b"ID3") => ("MP3", &["mp3"]),
        () if at(0, b"%PDF-") => ("PDF", &["pdf"]),
        () if at(0, b"8BPS") => ("Photoshop", &["psd", "psb"]),
        () if at(0, b"PK\x03\x04") => (
            "ZIP",
            &[
                "zip", "pixel", "docx", "xlsx", "pptx", "odt", "apk", "jar", "epub",
            ],
        ),
        () if at(0, b"\x1f\x8b") => ("gzip", &["gz", "tgz"]),
        () if at(0, b"\x7fELF") => ("ELF", &["", "so", "bin", "o", "appimage"]),
        () if at(0, b"MZ") => ("Windows program", &["exe", "dll", "sys"]),
        () => return None,
    })
}

pub fn size_text(bytes: u64) -> String {
    let mut value = bytes as f64;
    for unit in ["B", "KB", "MB", "GB"] {
        if value < 1024.0 {
            return if unit == "B" {
                format!("{bytes} B")
            } else {
                format!("{value:.1} {unit}")
            };
        }
        value /= 1024.0;
    }
    format!("{value:.1} TB")
}

/// UTC date and time of a Unix timestamp.
pub fn date_text(seconds: u64) -> String {
    let (days, rest) = (seconds / 86_400, seconds % 86_400);
    // Howard Hinnant's civil-from-days, counting years from March.
    let z = days + 719_468;
    let era = z / 146_097;
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let day = doy - (153 * mp + 2) / 5 + 1;
    let month = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = yoe + era * 400 + u64::from(month <= 2);
    format!(
        "{year:04}-{month:02}-{day:02} {:02}:{:02} UTC",
        rest / 3600,
        rest % 3600 / 60
    )
}

pub fn hex_dump(bytes: &[u8]) -> String {
    let mut out = String::new();
    for (i, line) in bytes.chunks(16).enumerate() {
        let _ = write!(out, "{:06x}  ", i * 16);
        for j in 0..16 {
            match line.get(j) {
                Some(b) => {
                    let _ = write!(out, "{b:02x} ");
                }
                None => out.push_str("   "),
            }
        }
        out.push(' ');
        out.extend(line.iter().map(|b| {
            if (0x20..0x7f).contains(b) {
                *b as char
            } else {
                '.'
            }
        }));
        out.push('\n');
    }
    out
}

fn preview(head: &[u8]) -> String {
    // A cut in the middle of a character is not a sign of a binary file.
    let text = match std::str::from_utf8(head) {
        Ok(text) => Some(text),
        Err(e) if e.error_len().is_none() => std::str::from_utf8(&head[..e.valid_up_to()]).ok(),
        Err(_) => None,
    };
    match text {
        Some(t) if !t.contains(|c: char| c.is_control() && !matches!(c, '\n' | '\r' | '\t')) => {
            t.to_owned()
        }
        _ => hex_dump(&head[..head.len().min(1024)]),
    }
}

fn metadata(path: &Path) -> Vec<(String, String)> {
    let Ok(file) = std::fs::File::open(path) else {
        return Vec::new();
    };
    let Ok(data) = exif::Reader::new().read_from_container(&mut BufReader::new(file)) else {
        return Vec::new();
    };
    data.fields()
        .filter(|f| f.ifd_num == exif::In::PRIMARY)
        .map(|f| {
            let mut value = f.display_value().with_unit(&data).to_string();
            if value.chars().count() > 120 {
                value = value.chars().take(120).collect::<String>() + "…";
            }
            (f.tag.to_string(), value)
        })
        .collect()
}

pub fn inspect(path: &Path) -> Result<Report> {
    let info = std::fs::metadata(path)?;
    if !info.is_file() {
        return Err(Error::msg("that is not a file"));
    }
    let mut file = std::fs::File::open(path)?;
    let mut hash = Sha256::new();
    let mut head = Vec::new();
    let mut buffer = vec![0; 1 << 20];
    loop {
        let read = file.read(&mut buffer)?;
        if read == 0 {
            break;
        }
        hash.update(&buffer[..read]);
        let wanted = PREVIEW.saturating_sub(head.len()).min(read);
        head.extend_from_slice(&buffer[..wanted]);
    }
    let digest = hash.finalize().iter().fold(String::new(), |mut s, b| {
        let _ = write!(s, "{b:02x}");
        s
    });

    let extension = path
        .extension()
        .map(|e| e.to_string_lossy().to_ascii_lowercase())
        .unwrap_or_default();
    let found = sniff(&head);
    let misnamed = found
        .filter(|(_, extensions)| !extensions.contains(&extension.as_str()))
        .map(|(name, _)| name);

    let name = path.file_name().unwrap_or_default().to_string_lossy();
    let mut rows = vec![
        ("Name".to_owned(), name.into_owned()),
        (
            "Size".to_owned(),
            format!("{} ({} B)", size_text(info.len()), info.len()),
        ),
        (
            "Format".to_owned(),
            found.map_or_else(|| extension.to_uppercase(), |(n, _)| n.to_owned()),
        ),
    ];
    if let Ok(Ok(age)) = info
        .modified()
        .map(|m| m.duration_since(std::time::UNIX_EPOCH))
    {
        rows.push(("Modified".to_owned(), date_text(age.as_secs())));
    }
    rows.push(("SHA-256".to_owned(), digest));
    let mut sections = vec![Section {
        title: "File",
        rows,
        translated: true,
    }];

    let mut media = Vec::new();
    match kind_of(path) {
        MediaKind::Image => {
            if let Ok((w, h)) = pixel_media::images::dimensions(path) {
                media.push(("Dimensions".to_owned(), format!("{w} × {h}")));
            }
            if let Ok((count, bits)) = pixel_media::images::channels(path) {
                media.push((
                    "Channels".to_owned(),
                    channels_text(count.into(), bits.into()),
                ));
            }
        }
        MediaKind::Video | MediaKind::Audio => {
            if let Ok(probe) = ffmpeg::probe(path) {
                let seconds = probe.duration.max(0.0) as u64;
                media.push((
                    "Duration".to_owned(),
                    format!("{}:{:02}", seconds / 60, seconds % 60),
                ));
                if probe.has_video {
                    let size = format!("{} × {}", probe.width, probe.height);
                    media.push(("Dimensions".to_owned(), size));
                }
            }
        }
        _ => {}
    }
    let mut layers = Vec::new();
    if found.is_some_and(|(format, _)| format == "Photoshop") {
        let mut start = Vec::new();
        std::fs::File::open(path)?
            .take(MAX_PSD_HEAD)
            .read_to_end(&mut start)?;
        if let Some(psd) = psd::read(&start) {
            media.push((
                "Dimensions".to_owned(),
                format!("{} × {}", psd.width, psd.height),
            ));
            let text = channels_text(psd.channels, psd.depth);
            media.push(("Channels".to_owned(), text));
            layers = psd.layers;
        }
    }
    if !media.is_empty() {
        sections.push(Section {
            title: "Media",
            rows: media,
            translated: true,
        });
    }
    if !layers.is_empty() {
        // The top one first, as editors list them.
        let rows = layers.into_iter().rev().enumerate();
        sections.push(Section {
            title: "Layers",
            rows: rows.map(|(i, name)| ((i + 1).to_string(), name)).collect(),
            translated: false,
        });
    }
    let tags = metadata(path);
    if !tags.is_empty() {
        sections.push(Section {
            title: "Metadata",
            rows: tags,
            translated: false,
        });
    }
    if kind_of(path) == MediaKind::Project && info.len() <= MAX_PROJECT {
        if let Ok(project) = Project::load(path) {
            let m = &project.manifest;
            let mut rows = vec![
                ("Application".to_owned(), m.app_id.clone()),
                ("Version".to_owned(), m.app_version.clone()),
                ("Created".to_owned(), date_text(m.created_unix)),
            ];
            rows.extend(
                project
                    .entries
                    .iter()
                    .map(|(name, data)| (name.clone(), size_text(data.len() as u64))),
            );
            sections.push(Section {
                title: "Project",
                rows,
                translated: false,
            });
        }
    }
    Ok(Report {
        path: path.to_path_buf(),
        sections,
        preview: preview(&head),
        misnamed,
    })
}

impl Report {
    /// The sections as plain text.
    pub fn text(&self) -> String {
        let mut out = String::new();
        for section in &self.sections {
            let _ = writeln!(out, "[{}]", section.title);
            for (label, value) in &section.rows {
                let _ = writeln!(out, "{label}: {value}");
            }
            out.push('\n');
        }
        out
    }
}
