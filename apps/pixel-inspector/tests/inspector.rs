use pixel_inspector::report::{date_text, inspect, size_text};
use pixel_inspector::strip::strip;
use pixel_inspector::App;
use pixel_ui::testing::Harness;
use std::path::PathBuf;

fn folder(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("pixel-inspector-{name}-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

#[test]
fn facts_are_formatted() {
    assert_eq!(date_text(0), "1970-01-01 00:00 UTC");
    assert_eq!(date_text(1_709_210_096), "2024-02-29 12:34 UTC");
    assert_eq!(size_text(999), "999 B");
    assert_eq!(size_text(1536), "1.5 KB");
}

#[test]
fn a_misnamed_picture_is_told_apart() {
    let dir = folder("name");
    let path = dir.join("photo.txt");
    let image = pixel_renderer::Raster::filled(3, 2, [9, 9, 9, 255]);
    pixel_media::images::save_png(&image, &path).unwrap();
    let report = inspect(&path).unwrap();
    assert_eq!(report.misnamed, Some("PNG"));
    assert_eq!(pixel_media::images::dimensions(&path).unwrap(), (3, 2));
    assert!(report.preview.starts_with("000000  89 50 4e 47"));
    std::fs::write(dir.join("a.txt"), "abc").unwrap();
    let text = inspect(&dir.join("a.txt")).unwrap();
    assert_eq!(text.preview, "abc");
    assert!(text
        .text()
        .contains("ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"));
    std::fs::remove_dir_all(dir).unwrap();
}

#[test]
fn metadata_goes_and_the_picture_stays() {
    let dir = folder("strip");
    let path = dir.join("a.png");
    let image = pixel_renderer::Raster::filled(4, 4, [1, 2, 3, 255]);
    let plain = pixel_media::images::encode_png(&image).unwrap();
    // A text chunk after the header, as cameras and editors add.
    let mut tagged = plain[..33].to_vec();
    tagged.extend_from_slice(b"\0\0\0\x06tEXtGPS\0MeXXXX");
    tagged.extend_from_slice(&plain[33..]);
    std::fs::write(&path, &tagged).unwrap();
    assert_eq!(strip(&tagged).unwrap(), plain);

    // The same for a JPEG comment.
    let jpeg = b"\xff\xd8\xff\xfe\0\x04hi\xff\xda\0\x02data\xff\xd9";
    assert_eq!(strip(jpeg).unwrap(), b"\xff\xd8\xff\xda\0\x02data\xff\xd9");
    assert!(strip(b"\xff\xd8\xff\xe1\xff\xff").is_err());
    assert!(strip(b"GIF89a").is_err());

    // And the EXIF and XMP chunks of a WebP, with the flags that announce them.
    let chunk = |name: &[u8], data: &[u8]| {
        let mut c = name.to_vec();
        c.extend_from_slice(&(data.len() as u32).to_le_bytes());
        c.extend_from_slice(data);
        c.resize(c.len() + data.len() % 2, 0);
        c
    };
    let webp = |chunks: &[Vec<u8>]| {
        let body = chunks.concat();
        let mut file = b"RIFF".to_vec();
        file.extend_from_slice(&(body.len() as u32 + 4).to_le_bytes());
        file.extend_from_slice(b"WEBP");
        file.extend(body);
        file
    };
    let picture = chunk(b"VP8 ", b"pixels!");
    let tagged = webp(&[
        chunk(b"VP8X", &[0x0c, 0, 0, 0, 3, 0, 0, 3, 0, 0]),
        picture.clone(),
        chunk(b"EXIF", b"where"),
        chunk(b"XMP ", b"who"),
    ]);
    let clean = webp(&[chunk(b"VP8X", &[0, 0, 0, 0, 3, 0, 0, 3, 0, 0]), picture]);
    assert_eq!(strip(&tagged).unwrap(), clean);
    assert!(strip(b"RIFF\x20\0\0\0WEBPEXIF\xff\xff\0\0").is_err());
    std::fs::remove_dir_all(dir).unwrap();
}

#[test]
fn the_report_arrives_and_lays_out() {
    let dir = folder("ui");
    let path = dir.join("n.md");
    std::fs::write(&path, "# hi").unwrap();
    for width in [1280.0, 420.0] {
        let mut h = Harness::new(App::default(), width, 800.0);
        h.frame(Vec::new());
        h.host.app.open(path.clone());
        for _ in 0..500 {
            h.frame(Vec::new());
            if h.host.app.report.is_some() {
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(2));
        }
        assert!(h.host.app.report.is_some());
        assert!(h.frame(Vec::new()) > 5);
    }
    std::fs::remove_dir_all(dir).unwrap();
}
