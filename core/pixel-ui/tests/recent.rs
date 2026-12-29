use pixel_ui::testing::Harness;
use pixel_ui::{PanelSpec, PixelApp, Shell};
use std::path::PathBuf;

const INFO: pixel_core::AppInfo = pixel_core::AppInfo {
    id: "pixel-test",
    name: "Test",
    tagline: "",
    accent: [100, 100, 100],
};

struct App;

impl PixelApp for App {
    fn info(&self) -> pixel_core::AppInfo {
        INFO
    }
    fn panels(&self) -> Vec<PanelSpec> {
        Vec::new()
    }
    fn panel(&mut self, _: &str, _: &mut egui::Ui, _: &mut Shell) {}
    fn workspace(&mut self, _: &mut egui::Ui, _: &mut Shell) {}
    fn file_chosen(&mut self, _: &str, _: PathBuf, _: &mut Shell) {}
    fn file_dropped(&mut self, _: PathBuf, _: &mut Shell) {}
}

#[test]
fn only_this_applications_projects_are_remembered() {
    let dir = std::env::temp_dir().join(format!("pixel-recent-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let mine = dir.join("mine.pixel");
    let other = dir.join("other.pixel");
    pixel_project::Project::new(INFO.id, "mine")
        .save(&mine)
        .unwrap();
    pixel_project::Project::new("pixel-other", "other")
        .save(&other)
        .unwrap();
    let mut h = Harness::new(App, 1000.0, 700.0);
    for path in [&other, &mine, &mine, &dir.join("gone.pixel")] {
        h.host.open_dropped(path.clone());
    }
    assert_eq!(h.host.shell.recent(INFO.id), [mine]);
    assert!(h.frame(Vec::new()) > 0);
    std::fs::remove_dir_all(dir).unwrap();
}
