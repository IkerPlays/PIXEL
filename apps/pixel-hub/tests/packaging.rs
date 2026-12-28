//! Catches a new application that the packaging scripts could not package.

use std::path::Path;

#[test]
fn every_application_has_what_packaging_needs() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    for entry in std::fs::read_dir(root.join("apps")).unwrap() {
        let dir = entry.unwrap().path();
        if !dir.join("Cargo.toml").exists() {
            continue;
        }
        let app = dir.file_name().unwrap().to_str().unwrap().to_owned();
        for needed in [
            dir.join(format!("resources/{app}.desktop")),
            root.join(format!("shared/icons/{app}.png")),
        ] {
            assert!(needed.is_file(), "missing {}", needed.display());
        }
    }
}
