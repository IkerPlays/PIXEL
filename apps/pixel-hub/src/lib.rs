//! PIXEL Hub: one application with the whole suite inside.

use pixel_core::AppInfo;
use pixel_ui::{PanelSpec, PixelApp, Shell};
use std::path::PathBuf;

pub const ICON: &[u8] = include_bytes!("../../../shared/icons/pixel-hub.png");
pub const INFO: AppInfo = AppInfo {
    id: "pixel-hub",
    name: "PIXEL Hub",
    tagline: "The PIXEL creative suite in one application.",
    accent: [120, 150, 255],
};

/// Applications that are planned but not built yet.
const PLANNED: [(&str, &str); 4] = [
    ("PIXEL Motion", "2D animation and motion graphics."),
    ("PIXEL Video", "Video editing and post-production."),
    ("PIXEL Audio", "Audio editing and production."),
    ("PIXEL Assets", "Asset and project management."),
];

#[derive(Default)]
pub struct App {
    draw: pixel_draw::App,
    in_draw: bool,
}

impl App {
    pub fn open_draw(&mut self, shell: &mut Shell) {
        self.in_draw = true;
        shell.restyle();
    }

    pub fn home(&mut self, shell: &mut Shell) {
        self.in_draw = false;
        shell.restyle();
    }
}

impl PixelApp for App {
    fn info(&self) -> AppInfo {
        if self.in_draw {
            pixel_draw::INFO
        } else {
            INFO
        }
    }

    fn panels(&self) -> Vec<PanelSpec> {
        if self.in_draw {
            self.draw.panels()
        } else {
            Vec::new()
        }
    }

    fn panel(&mut self, id: &str, ui: &mut egui::Ui, shell: &mut Shell) {
        self.draw.panel(id, ui, shell);
    }

    fn has_toolbar(&self) -> bool {
        self.in_draw
    }

    fn toolbar(&mut self, ui: &mut egui::Ui, shell: &mut Shell) {
        if self.in_draw {
            self.draw.toolbar(ui, shell);
        }
    }

    fn menus(&mut self, ui: &mut egui::Ui, shell: &mut Shell) {
        if self.in_draw {
            if ui.button(shell.t("Home")).clicked() {
                self.home(shell);
            }
            self.draw.menus(ui, shell);
        }
    }

    fn workspace(&mut self, ui: &mut egui::Ui, shell: &mut Shell) {
        if self.in_draw {
            return self.draw.workspace(ui, shell);
        }
        egui::ScrollArea::vertical().show(ui, |ui| {
            ui.add_space(24.0);
            ui.vertical_centered(|ui| {
                ui.heading("PIXEL");
                ui.label("Free. Open Source. Built for Creators.");
                ui.add_space(20.0);
                let width = ui.available_width().min(420.0);
                let [r, g, b] = pixel_draw::INFO.accent;
                let draw = egui::Button::new(
                    egui::RichText::new(format!(
                        "PIXEL Draw\n{}",
                        shell.t("Digital painting and image editing.")
                    ))
                    .color(egui::Color32::from_rgb(20, 14, 12)),
                )
                .fill(egui::Color32::from_rgb(r, g, b))
                .min_size(egui::vec2(width, 72.0));
                if ui.add(draw).clicked() {
                    self.open_draw(shell);
                }
                if ui.button(shell.t("Open project…")).clicked() {
                    shell.open("open", "Open project…", &["pixel"]);
                }
                ui.add_space(16.0);
                for (name, about) in PLANNED {
                    let text = format!("{name} — {}\n{}", shell.t("Coming soon"), shell.t(about));
                    ui.add_enabled(
                        false,
                        egui::Button::new(text).min_size(egui::vec2(width, 56.0)),
                    );
                }
            });
        });
    }

    fn status(&self) -> String {
        if self.in_draw {
            self.draw.status()
        } else {
            String::new()
        }
    }

    fn update(&mut self, ctx: &egui::Context, shell: &mut Shell) {
        if self.in_draw {
            self.draw.update(ctx, shell);
        }
    }

    fn file_chosen(&mut self, tag: &str, path: PathBuf, shell: &mut Shell) {
        self.open_draw(shell);
        self.draw.file_chosen(tag, path, shell);
    }

    fn file_dropped(&mut self, path: PathBuf, shell: &mut Shell) {
        self.open_draw(shell);
        self.draw.file_dropped(path, shell);
    }
}

#[cfg(all(target_os = "android", feature = "android-entry"))]
#[no_mangle]
fn android_main(app: pixel_ui::AndroidApp) {
    pixel_ui::run_android(app, App::default, ICON);
}
