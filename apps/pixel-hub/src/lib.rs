//! PIXEL Hub: one application with the whole suite inside.

use pixel_core::AppInfo;
use pixel_ui::{motion, theme, widgets, PanelSpec, PixelApp, Shell};
use std::path::PathBuf;

pub const ICON: &[u8] = include_bytes!("../../../shared/icons/pixel-hub.png");
pub const INFO: AppInfo = AppInfo {
    id: "pixel-hub",
    name: "PIXEL Hub",
    tagline: "The PIXEL creative suite in one application.",
    accent: [120, 150, 255],
};

/// Applications that are planned but not built yet.
const PLANNED: [(&str, &str, [u8; 3]); 4] = [
    (
        "PIXEL Motion",
        "2D animation and motion graphics.",
        [180, 110, 255],
    ),
    (
        "PIXEL Video",
        "Video editing and post-production.",
        [80, 140, 255],
    ),
    (
        "PIXEL Audio",
        "Audio editing and production.",
        [50, 200, 140],
    ),
    (
        "PIXEL Assets",
        "Asset and project management.",
        [240, 180, 50],
    ),
];

#[derive(Default)]
pub struct App {
    draw: pixel_draw::App,
    in_draw: bool,
    icon: Option<egui::TextureHandle>,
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

impl App {
    fn cards(&mut self, ui: &mut egui::Ui, shell: &mut Shell, icon: &egui::TextureHandle) {
        let id = |n: usize| egui::Id::unique(("pixel-hub-card", n));
        motion::appear(ui, id(0), 0.0, |ui| {
            let title = egui::RichText::new("PIXEL")
                .family(theme::strong_family())
                .size(40.0);
            ui.label(title);
            ui.weak("Free. Open Source. Built for Creators.");
        });
        ui.add_space(20.0);
        motion::appear(ui, id(1), 0.06, |ui| {
            if draw_card(ui, shell, icon).clicked() {
                self.open_draw(shell);
            }
        });
        ui.add_space(4.0);
        motion::appear(ui, id(2), 0.12, |ui| {
            if ui.button(shell.t("Open project…")).clicked() {
                shell.open("open", "Open project…", &["pixel"]);
            }
        });
        ui.add_space(22.0);
        motion::appear(ui, id(3), 0.18, |ui| {
            widgets::title(ui, &shell.t("Coming soon"));
        });
        let columns = if ui.available_width() > 520.0 { 2 } else { 1 };
        let cell = (ui.available_width() - 10.0 * (columns - 1) as f32) / columns as f32;
        for (row, pair) in PLANNED.chunks(columns).enumerate() {
            motion::appear(ui, id(4 + row), 0.22 + row as f64 * 0.05, |ui| {
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 10.0;
                    for (name, about, color) in pair {
                        planned_card(ui, name, &shell.t(about), *color, cell);
                    }
                });
            });
        }
        ui.add_space(24.0);
    }
}

/// The big entry to PIXEL Draw; it lifts when hovered.
fn draw_card(ui: &mut egui::Ui, shell: &Shell, icon: &egui::TextureHandle) -> egui::Response {
    let (rect, response) = ui.allocate_exact_size(
        egui::vec2(ui.available_width(), 116.0),
        egui::Sense::click(),
    );
    let enabled = ui.is_enabled();
    response.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, enabled, "PIXEL Draw"));
    let hover = ui
        .ctx()
        .animate_bool(response.id, response.hovered() || response.has_focus());
    let rect = rect.translate(egui::vec2(0.0, -3.0 * hover));
    let [r, g, b] = pixel_draw::INFO.accent;
    let accent = egui::Color32::from_rgb(r, g, b);
    let painter = ui.painter();
    let glow = egui::epaint::Shadow {
        offset: [0, 10],
        blur: 34,
        spread: 0,
        color: accent.gamma_multiply(0.12 + 0.28 * hover),
    };
    painter.add(glow.as_shape(rect, 18.0));
    painter.rect(
        rect,
        18.0,
        ui.visuals().panel_fill,
        egui::Stroke::new(1.0 + hover, accent.gamma_multiply(0.35 + 0.65 * hover)),
        egui::StrokeKind::Inside,
    );
    let image =
        egui::Rect::from_min_size(rect.min + egui::vec2(22.0, 22.0), egui::Vec2::splat(72.0));
    let uv = egui::Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0));
    painter.image(
        icon.id(),
        image.expand(3.0 * hover),
        uv,
        egui::Color32::WHITE,
    );
    let text = ui.visuals().text_color();
    let left = image.right() + 20.0;
    painter.text(
        egui::pos2(left, rect.center().y - 14.0),
        egui::Align2::LEFT_CENTER,
        "PIXEL Draw",
        egui::FontId::new(22.0, theme::strong_family()),
        text,
    );
    let about = painter.layout(
        shell.t("Digital painting and image editing."),
        egui::TextStyle::Body.resolve(ui.style()),
        ui.visuals().weak_text_color(),
        rect.right() - left - 16.0,
    );
    painter.galley(egui::pos2(left, rect.center().y + 4.0), about, text);
    response.on_hover_cursor(egui::CursorIcon::PointingHand)
}

fn planned_card(ui: &mut egui::Ui, name: &str, about: &str, color: [u8; 3], width: f32) {
    let (rect, _) = ui.allocate_exact_size(egui::vec2(width, 84.0), egui::Sense::hover());
    let painter = ui.painter();
    painter.rect(
        rect,
        14.0,
        ui.visuals().panel_fill.gamma_multiply(0.6),
        ui.visuals().widgets.noninteractive.bg_stroke,
        egui::StrokeKind::Inside,
    );
    let [r, g, b] = color;
    painter.circle_filled(
        rect.min + egui::vec2(22.0, 25.0),
        5.0,
        egui::Color32::from_rgb(r, g, b),
    );
    painter.text(
        rect.min + egui::vec2(38.0, 25.0),
        egui::Align2::LEFT_CENTER,
        name,
        egui::FontId::new(14.5, theme::strong_family()),
        ui.visuals().text_color(),
    );
    let galley = painter.layout(
        about.to_owned(),
        egui::TextStyle::Small.resolve(ui.style()),
        ui.visuals().weak_text_color(),
        width - 32.0,
    );
    painter.galley(
        rect.min + egui::vec2(16.0, 42.0),
        galley,
        ui.visuals().weak_text_color(),
    );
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
        let icon = self
            .icon
            .get_or_insert_with(|| {
                let image = eframe::icon_data::from_png_bytes(pixel_draw::ICON).unwrap_or_default();
                let size = [image.width as usize, image.height as usize];
                ui.ctx().load_texture(
                    "draw-icon",
                    egui::ColorImage::from_rgba_unmultiplied(size, &image.rgba),
                    egui::TextureOptions::LINEAR,
                )
            })
            .clone();
        egui::ScrollArea::vertical()
            .auto_shrink([false, false])
            .show(ui, |ui| {
                let width = (ui.available_width() - 32.0).clamp(200.0, 680.0);
                let side = ((ui.available_width() - width) / 2.0).max(0.0);
                let top = (ui.available_height() * 0.08).max(24.0);
                ui.add_space(top);
                ui.horizontal(|ui| {
                    ui.add_space(side);
                    ui.vertical(|ui| {
                        ui.set_width(width);
                        self.cards(ui, shell, &icon);
                    });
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
