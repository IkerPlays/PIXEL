use pixel_project::{history, Project};
use pixel_recovery::App;
use pixel_ui::testing::Harness;

#[test]
fn restores_a_copy_without_touching_history_or_existing_files() {
    let dir = std::env::temp_dir().join(format!("pixel-recovery-{}", std::process::id()));
    let root = dir.join("history");
    let mut project = Project::new("pixel-draw", "cat");
    project.entries.insert("a".into(), vec![1]);
    history::keep(&root, &project).unwrap();

    let mut h = Harness::new(App::at(root, dir.join("out")), 900.0, 700.0);
    assert!(h.frame(Vec::new()) > 5);
    let version = h.host.app.versions[0].clone();
    h.host.app.query = "CA".into();
    h.host.app.app = Some("pixel-draw".into());
    assert_eq!(h.host.app.shown().len(), 1);
    h.host.app.query = "dog".into();
    assert!(h.host.app.shown().is_empty());
    assert!(h.frame(Vec::new()) > 1);
    h.host.app.query.clear();
    let first = h.host.app.restore(&version).unwrap();
    let second = h.host.app.restore(&version).unwrap();
    assert_ne!(first, second);
    assert_eq!(Project::load(&second).unwrap().entries["a"], [1]);
    h.host.app.delete(&version).unwrap();
    assert!(h.host.app.versions.is_empty() && first.exists());
    assert!(h.frame(Vec::new()) > 1);
    std::fs::remove_dir_all(dir).unwrap();
}
