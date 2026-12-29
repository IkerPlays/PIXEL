use pixel_plugin_api::{Limits, Manifest, Plugin, Registry};
use std::path::Path;

fn examples() -> Registry {
    let mut reg = Registry::default();
    reg.discover(&Path::new(env!("CARGO_MANIFEST_DIR")).join("../../plugins/examples"));
    assert!(reg.problems.is_empty(), "{:?}", reg.problems);
    reg
}

#[test]
fn example_plugins_run() {
    let mut reg = examples();
    assert_eq!(reg.for_app("pixel-draw").count(), 5);
    let mut pixels = vec![10, 20, 30, 200, 0, 0, 0, 255];
    reg.load("org.pixel.invert")
        .unwrap()
        .apply_image(&mut pixels, 2, 1)
        .unwrap();
    assert_eq!(pixels, [245, 235, 225, 200, 255, 255, 255, 255]);
    reg.load("org.pixel.grayscale")
        .unwrap()
        .apply_image(&mut pixels, 2, 1)
        .unwrap();
    assert_eq!(pixels[0], pixels[1]);
    reg.unload("org.pixel.invert").unwrap();
    assert!(!reg.is_loaded("org.pixel.invert"));
}

#[test]
fn sandbox_rejects_imports_endless_loops_and_missing_permission() {
    let manifest = |perms: &str| {
        Manifest::parse(&format!(
            "id='t'\nname='t'\nversion='1.0.0'\napi='^1'\nentry='t.wat'\napps=[]\n{perms}"
        ))
        .unwrap()
    };
    let limits = Limits {
        memory_bytes: 1 << 20,
        fuel: 10_000,
    };
    let import = r#"(module (import "env" "open" (func)))"#;
    assert!(Plugin::load(manifest(""), import.as_bytes(), limits).is_err());

    let spin = r#"(module (memory (export "memory") 1)
        (func (export "alloc") (param i32) (result i32) i32.const 0)
        (func (export "apply") (param i32 i32 i32) (loop br 0)))"#;
    let mut px = [0u8; 4];
    let mut p = Plugin::load(manifest("permissions=['image']"), spin.as_bytes(), limits).unwrap();
    assert!(p.apply_image(&mut px, 1, 1).is_err());
    let mut p = Plugin::load(manifest(""), spin.as_bytes(), limits).unwrap();
    assert!(p.apply_image(&mut px, 1, 1).is_err());
}

#[test]
fn every_example_filter_runs_and_keeps_alpha() {
    let mut reg = Registry::default();
    reg.discover(&Path::new(env!("CARGO_MANIFEST_DIR")).join("../../plugins/examples"));
    assert!(reg.problems.is_empty(), "{:?}", reg.problems);
    let ids: Vec<String> = reg
        .for_app("pixel-draw")
        .map(|d| d.manifest.id.clone())
        .collect();
    assert_eq!(ids.len(), 5);
    for id in ids {
        let mut pixels = vec![200, 120, 40, 77, 10, 20, 30, 255];
        reg.load(&id)
            .unwrap()
            .apply_image(&mut pixels, 2, 1)
            .unwrap();
        assert_eq!((pixels[3], pixels[7]), (77, 255), "{id}");
    }
}
