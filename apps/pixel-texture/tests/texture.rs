use pixel_texture::generate::{heights, preset, render, Layer, Map, Material, Pattern, PRESETS};
use pixel_texture::App;
use pixel_ui::testing::Harness;

/// The jump across the edge is no bigger than the jumps inside.
fn seamless(material: &Material) -> bool {
    let size = 96;
    let h = heights(material, size);
    let at = |x: usize, y: usize| h[y * size + x];
    let mut inside = 0.0f32;
    let mut across = 0.0f32;
    for a in 0..size {
        for b in 0..size - 1 {
            inside = inside.max((at(b + 1, a) - at(b, a)).abs());
            inside = inside.max((at(a, b + 1) - at(a, b)).abs());
        }
        across = across.max((at(0, a) - at(size - 1, a)).abs());
        across = across.max((at(a, 0) - at(a, size - 1)).abs());
    }
    across <= inside + 1e-4
}

#[test]
fn every_pattern_and_preset_tiles() {
    for (pattern, name) in Pattern::ALL {
        let material = Material {
            layers: vec![Layer::new(pattern, 5)],
            ..Material::default()
        };
        assert!(seamless(&material), "{name}");
    }
    for name in PRESETS {
        assert!(seamless(&preset(name)), "{name}");
    }
}

#[test]
fn maps_have_the_expected_values() {
    let mut material = Material {
        relief: 0.0,
        ..Material::default()
    };
    let normal = render(&material, Map::Normal, 32);
    assert_eq!(normal.pixel(3, 9), [128, 128, 255, 255]);
    material.roughness = [0.0, 0.0];
    assert_eq!(
        render(&material, Map::Roughness, 32).pixel(5, 5),
        [0, 0, 0, 255]
    );
    let height = render(&material, Map::Height, 32);
    material.seed += 1;
    assert_ne!(render(&material, Map::Height, 32).pixels, height.pixels);
}

#[test]
fn maps_and_projects_are_written_and_the_window_draws() {
    let dir = std::env::temp_dir().join(format!("pixel-texture-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let mut app = App::default();
    app.size = 64;
    let files = app.export_maps(&dir.join("rock.png")).unwrap();
    assert_eq!(files.len(), 5);
    assert!(dir.join("rock_normal.png").is_file());
    app.use_preset("Wood");
    app.commit();
    app.undo();
    assert_eq!(app.material, Material::default());
    app.save_project(&dir.join("m")).unwrap();
    let mut back = App::default();
    back.open_project(&dir.join("m.pixel")).unwrap();
    assert_eq!(back.material, app.material);
    std::fs::remove_dir_all(dir).unwrap();
    for width in [1280.0, 420.0] {
        let mut h = Harness::new(App::default(), width, 800.0);
        assert!(h.frame(Vec::new()) > 5);
    }
}

#[test]
fn occlusion_darkens_only_the_hollows() {
    let flat = Material {
        layers: Vec::new(),
        ..Material::default()
    };
    let map = render(&flat, Map::Occlusion, 32);
    assert!(map.pixels.iter().all(|&v| v == 255));
    let bricks = render(&preset("Brick wall"), Map::Occlusion, 64);
    let shades = bricks.pixels.chunks(4).map(|p| p[0]);
    assert!(shades.clone().any(|v| v < 220) && shades.clone().any(|v| v == 255));
}
