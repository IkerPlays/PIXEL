use pixel_photo::develop::{histogram, Crop, Settings};
use pixel_photo::App;
use pixel_renderer::Raster;
use pixel_ui::testing::Harness;

fn two_tone() -> Raster {
    let mut r = Raster::filled(40, 20, [40, 40, 40, 255]);
    for y in 0..20 {
        for x in 20..40 {
            r.set_pixel(x, y, [200, 120, 60, 255]);
        }
    }
    r
}

#[test]
fn auto_stretches_a_dull_picture_and_leaves_a_flat_one() {
    let mut dull = Raster::filled(20, 10, [70, 70, 70, 255]);
    for y in 0..10 {
        for x in 10..20 {
            dull.set_pixel(x, y, [150, 150, 150, 255]);
        }
    }
    let settings = Settings::default().auto(&dull);
    let out = settings.apply(&dull);
    let (low, high) = (out.pixel(0, 0)[0], out.pixel(19, 0)[0]);
    assert!(low < 70 && high > 190, "{low} {high} {settings:?}");
    let flat = Raster::filled(8, 8, [90, 90, 90, 255]);
    assert_eq!(Settings::default().auto(&flat), Settings::default());
}

#[test]
fn neutral_settings_change_nothing_and_sliders_do() {
    let source = two_tone();
    assert_eq!(Settings::default().apply(&source).pixels, source.pixels);
    let brighter = Settings {
        exposure: 1.0,
        ..Settings::default()
    };
    assert_eq!(brighter.apply(&source).pixel(0, 0), [80, 80, 80, 255]);
    let grey = Settings {
        monochrome: true,
        ..Settings::default()
    };
    let [r, g, b, _] = grey.apply(&source).pixel(30, 0);
    assert!(r == g && g == b);
}

#[test]
fn turning_and_cropping() {
    let source = two_tone();
    let turned = Settings {
        turns: 1,
        ..Settings::default()
    }
    .apply(&source);
    assert_eq!((turned.width, turned.height), (20, 40));
    // Clockwise: the left half ends up on top.
    assert_eq!(turned.pixel(0, 0), [40, 40, 40, 255]);
    let right = Settings {
        crop: Crop::Square,
        crop_x: 1.0,
        ..Settings::default()
    }
    .apply(&source);
    assert_eq!((right.width, right.height), (20, 20));
    assert_eq!(right.pixel(0, 0), [200, 120, 60, 255]);
    let small = source.fitted(10, 10);
    assert_eq!((small.width, small.height), (10, 5));
    assert!(histogram(&source).contains(&1.0));
}

#[test]
fn library_round_trips_undoes_and_lays_out() {
    let dir = std::env::temp_dir().join(format!("pixel-photo-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let file = dir.join("a.png");
    pixel_media::images::save_png(&two_tone(), &file).unwrap();
    let mut app = App::default();
    app.import(&file).unwrap();
    app.settings().unwrap().contrast = 0.5;
    app.commit();
    app.undo();
    assert_eq!(*app.settings().unwrap(), Settings::default());
    app.settings().unwrap().turns = 1;
    app.save_project(&dir.join("lib")).unwrap();
    let mut back = App::default();
    back.open_project(&dir.join("lib.pixel")).unwrap();
    assert_eq!(back.photos, app.photos);
    let developed = back.develop().unwrap();
    assert_eq!((developed.width, developed.height), (20, 40));
    let jpeg = dir.join("a.jpg");
    pixel_media::images::save_jpeg(&developed, &jpeg, 90).unwrap();
    assert_eq!(pixel_media::images::load(&jpeg).unwrap().width, 20);
    for width in [1280.0, 420.0] {
        let mut app = App::default();
        app.import(&file).unwrap();
        let mut h = Harness::new(app, width, 800.0);
        assert!(h.frame(Vec::new()) > 5);
    }
    back.remove();
    assert!(back.photos.is_empty());
    std::fs::remove_dir_all(dir).unwrap();
}

#[test]
fn every_photo_goes_into_one_zip() {
    let dir = std::env::temp_dir().join(format!("pixel-photo-all-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let picture = dir.join("same.png");
    pixel_media::images::save_png(&two_tone(), &picture).unwrap();
    let mut app = App::default();
    app.import(&picture).unwrap();
    app.import(&picture).unwrap();
    let job = app.export_all(&dir.join("out"));
    let path = loop {
        if let Some(done) = job.poll() {
            break done.unwrap().unwrap();
        }
        std::thread::sleep(std::time::Duration::from_millis(10));
    };
    let bytes = std::fs::read(path).unwrap();
    let has = |name: &[u8]| bytes.windows(name.len()).any(|w| w == name);
    assert!(has(b"001-same.jpg") && has(b"002-same.jpg"));
    std::fs::remove_dir_all(dir).unwrap();
}
