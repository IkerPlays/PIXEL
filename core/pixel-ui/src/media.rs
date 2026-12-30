//! Widgets for time-based media: waveforms, time rulers and thumbnails.

use egui::{pos2, vec2, Color32, ColorImage, Painter, Rect, TextureHandle, TextureOptions};
use pixel_media::capture::{self, Device, DeviceKind, System};
use pixel_renderer::Raster;

pub fn texture(ctx: &egui::Context, name: &str, image: &Raster) -> TextureHandle {
    let pixels = ColorImage::from_rgba_unmultiplied([image.width, image.height], &image.pixels);
    ctx.load_texture(name, pixels, TextureOptions::LINEAR)
}

/// Draws peaks (0..=1) across `rect`, mirrored around the middle.
pub fn waveform(painter: &Painter, rect: Rect, peaks: &[f32], color: Color32) {
    if peaks.is_empty() {
        return;
    }
    let step = rect.width() / peaks.len() as f32;
    for (i, peak) in peaks.iter().enumerate() {
        let x = rect.left() + (i as f32 + 0.5) * step;
        let half = (peak.min(1.0) * rect.height() * 0.5).max(0.5);
        painter.line_segment(
            [
                pos2(x, rect.center().y - half),
                pos2(x, rect.center().y + half),
            ],
            (step.max(1.0), color),
        );
    }
}

/// Time ruler; returns the time under the pointer while it is pressed on the ruler.
pub fn ruler(ui: &mut egui::Ui, offset: f32, pixels_per_second: f32, width: f32) -> Option<f64> {
    let (rect, response) = ui.allocate_exact_size(vec2(width, 20.0), egui::Sense::click_and_drag());
    let color = ui.visuals().weak_text_color();
    let step = [0.5, 1.0, 2.0, 5.0, 10.0, 30.0, 60.0, 300.0]
        .into_iter()
        .find(|s| s * pixels_per_second >= 60.0)
        .unwrap_or(600.0);
    let count = ((rect.width() - offset) / (step * pixels_per_second)).max(0.0) as usize;
    for i in 0..=count {
        let t = i as f32 * step;
        let x = rect.left() + offset + t * pixels_per_second;
        ui.painter().line_segment(
            [pos2(x, rect.bottom() - 6.0), pos2(x, rect.bottom())],
            (1.0, color),
        );
        ui.painter().text(
            pos2(x + 2.0, rect.top()),
            egui::Align2::LEFT_TOP,
            format!("{}:{:04.1}", (t / 60.0) as u32, t % 60.0),
            egui::FontId::proportional(10.0),
            color,
        );
    }
    response
        .interact_pointer_pos()
        .map(|p| (((p.x - rect.left() - offset) / pixels_per_second).max(0.0)) as f64)
}

/// A menu of the devices this computer has; they are looked for when asked.
pub fn pick_device(
    ui: &mut egui::Ui,
    button: &str,
    empty: &str,
    kind: DeviceKind,
    device: &mut String,
) {
    let Some(system) = System::current() else {
        return;
    };
    let id = egui::Id::unique(("devices", kind == DeviceKind::Camera));
    let menu = ui.menu_button(button, |ui| {
        let found: Vec<Device> = ui.data_mut(|d| {
            d.get_temp_mut_or_insert_with(id, || capture::devices(system, kind))
                .clone()
        });
        if found.is_empty() {
            ui.weak(empty);
        }
        for one in found {
            if ui.selectable_label(*device == one.id, one.name).clicked() {
                *device = one.id;
                ui.close();
            }
        }
    });
    // Looked for again each time the menu is opened.
    if menu.response.clicked() {
        ui.data_mut(|d| d.remove::<Vec<Device>>(id));
    }
}
