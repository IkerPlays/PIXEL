//! The start screen: drifting color, one big card per application and recent projects.

use egui::epaint::{Mesh, Shadow};
use egui::{pos2, vec2, Color32, Rect, Sense, Shape, Stroke, StrokeKind};
use pixel_ui::{brand, motion, theme, widgets, Shell};
use std::path::PathBuf;

pub(crate) struct Entry {
    pub info: pixel_core::AppInfo,
}

pub(crate) enum Action {
    Launch(usize),
    OpenDialog,
    OpenFile(PathBuf),
}

const PLANNED: [(&str, [u8; 3]); 1] = [("PIXEL Motion", [180, 110, 255])];

fn color([r, g, b]: [u8; 3]) -> Color32 {
    Color32::from_rgb(r, g, b)
}

/// Three soft lights that wander slowly behind the content.
fn backdrop(ui: &egui::Ui, rect: Rect, colors: [Color32; 3]) {
    let still = ui.style().animation_time <= 0.0;
    let time = if still {
        0.0
    } else {
        ui.ctx()
            .request_repaint_after(std::time::Duration::from_millis(33));
        ui.input(|i| i.time) as f32
    };
    let strength = if ui.visuals().dark_mode { 0.16 } else { 0.22 };
    let radius = rect.width().max(rect.height()) * 0.42;
    for (i, tint) in colors.into_iter().enumerate() {
        let phase = i as f32 * 2.1;
        let center = rect.min
            + rect.size()
                * vec2(
                    0.2 + 0.3 * i as f32 + 0.08 * (time * 0.17 + phase).sin(),
                    0.3 + 0.18 * (time * 0.13 + phase * 1.7).cos(),
                );
        let mut mesh = Mesh::default();
        mesh.colored_vertex(center, tint.gamma_multiply(strength));
        const SIDES: u32 = 40;
        for k in 0..=SIDES {
            let angle = k as f32 / SIDES as f32 * std::f32::consts::TAU;
            mesh.colored_vertex(
                center + radius * vec2(angle.cos(), angle.sin()),
                Color32::TRANSPARENT,
            );
        }
        for k in 1..=SIDES {
            mesh.add_triangle(0, k, k + 1);
        }
        ui.painter().with_clip_rect(rect).add(Shape::mesh(mesh));
    }
}

/// A large tile that lifts and glows on hover and sinks when pressed.
fn app_card(
    ui: &mut egui::Ui,
    shell: &Shell,
    entry: &Entry,
    icon: &egui::TextureHandle,
    size: egui::Vec2,
) -> egui::Response {
    let (rect, response) = ui.allocate_exact_size(size, Sense::click());
    let name = entry.info.name;
    response.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, name));
    let ctx = ui.ctx();
    let hover = ctx.animate_bool_with_time(
        response.id,
        response.hovered() || response.has_focus(),
        ui.style().animation_time * 1.4,
    );
    let press = ctx.animate_bool_with_time(
        response.id.with("press"),
        response.is_pointer_button_down_on(),
        ui.style().animation_time * 0.5,
    );
    let rect = rect
        .translate(vec2(0.0, -6.0 * hover))
        .expand(2.0 * hover - 4.0 * press);
    let accent = color(entry.info.accent);
    let painter = ui.painter().clone();
    let glow = Shadow {
        offset: [0, 14],
        blur: 40,
        spread: 0,
        color: accent.gamma_multiply(0.08 + 0.3 * hover),
    };
    painter.add(glow.as_shape(rect, 22.0));
    painter.rect(
        rect,
        22.0,
        ui.visuals().panel_fill.gamma_multiply(0.92),
        Stroke::new(1.0 + hover, accent.gamma_multiply(0.25 + 0.75 * hover)),
        StrokeKind::Inside,
    );
    // Wide cards put the icon on the left, tall ones on top.
    let wide = size.x > size.y * 1.8;
    let side = if wide { 64.0 } else { 76.0 };
    let image = if wide {
        Rect::from_min_size(
            pos2(rect.left() + 20.0, rect.center().y - side / 2.0),
            vec2(side, side),
        )
    } else {
        Rect::from_min_size(rect.min + vec2(22.0, 22.0), vec2(side, side))
    };
    // A band of light crosses the card when the pointer arrives.
    if hover > 0.0 && hover < 1.0 {
        let x = rect.left() - 80.0 + (rect.width() + 160.0) * hover;
        let tint = Color32::WHITE.gamma_multiply(0.09 * (1.0 - hover));
        let mut band = Mesh::default();
        for (dx, color) in [
            (-60.0, Color32::TRANSPARENT),
            (0.0, tint),
            (60.0, Color32::TRANSPARENT),
        ] {
            band.colored_vertex(pos2(x + dx + 30.0, rect.top()), color);
            band.colored_vertex(pos2(x + dx - 30.0, rect.bottom()), color);
        }
        for k in [0, 2] {
            band.add_triangle(k, k + 1, k + 2);
            band.add_triangle(k + 1, k + 3, k + 2);
        }
        painter
            .with_clip_rect(rect.shrink(2.0))
            .add(Shape::mesh(band));
    }
    let uv = Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0));
    painter.image(icon.id(), image.expand(4.0 * hover), uv, Color32::WHITE);
    motion::ripple(ui, &response, rect, accent);
    let (at, width) = if wide {
        (
            pos2(image.right() + 18.0, rect.center().y - 24.0),
            rect.right() - image.right() - 30.0,
        )
    } else {
        (
            pos2(rect.left() + 22.0, image.bottom() + 16.0),
            rect.width() - 44.0,
        )
    };
    painter.text(
        at,
        egui::Align2::LEFT_TOP,
        name,
        egui::FontId::new(20.0, theme::strong_family()),
        ui.visuals().text_color(),
    );
    let about = painter.layout(
        shell.t(entry.info.tagline),
        egui::TextStyle::Body.resolve(ui.style()),
        ui.visuals().weak_text_color(),
        width,
    );
    painter.galley(at + vec2(0.0, 30.0), about, ui.visuals().text_color());
    response.on_hover_cursor(egui::CursorIcon::PointingHand)
}

fn recent_row(ui: &mut egui::Ui, path: &std::path::Path) -> egui::Response {
    let (rect, response) = ui.allocate_exact_size(vec2(ui.available_width(), 46.0), Sense::click());
    let name = path.file_name().unwrap_or_default().to_string_lossy();
    response.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, &name));
    let hover = ui.ctx().animate_bool(response.id, response.hovered());
    let painter = ui.painter();
    painter.rect_filled(
        rect,
        12.0,
        ui.visuals().panel_fill.gamma_multiply(0.6 + 0.4 * hover),
    );
    painter.text(
        pos2(rect.left() + 16.0 + 4.0 * hover, rect.center().y),
        egui::Align2::LEFT_CENTER,
        name,
        egui::TextStyle::Body.resolve(ui.style()),
        ui.visuals().text_color(),
    );
    response.on_hover_cursor(egui::CursorIcon::PointingHand)
}

pub(crate) fn show(
    ui: &mut egui::Ui,
    shell: &Shell,
    entries: &[Entry],
    recent: &[PathBuf],
) -> Option<Action> {
    let area = ui.max_rect();
    let colors = [0, 1, 2].map(|i| color(entries[i % entries.len()].info.accent));
    backdrop(ui, area, colors);
    let mut action = None;
    egui::ScrollArea::vertical()
        .auto_shrink([false, false])
        .show(ui, |ui| {
            let width = (ui.available_width() - 32.0).clamp(240.0, 900.0);
            let side = ((ui.available_width() - width) / 2.0).max(0.0);
            ui.add_space((ui.available_height() * 0.07).max(20.0));
            ui.horizontal(|ui| {
                ui.add_space(side);
                ui.vertical(|ui| {
                    ui.set_width(width);
                    let id = |n: usize| egui::Id::unique(("pixel-hub", n));
                    motion::appear(ui, id(0), 0.0, |ui| {
                        ui.label(
                            egui::RichText::new("PIXEL")
                                .family(theme::strong_family())
                                .size(48.0),
                        );
                        ui.weak(shell.t("Free. Open Source. Built for Creators."));
                    });
                    ui.add_space(24.0);
                    let columns = if width >= 820.0 {
                        4
                    } else if width >= 560.0 {
                        2
                    } else {
                        1
                    };
                    let gap = 16.0;
                    let each = (width - (columns - 1) as f32 * gap) / columns as f32;
                    let size = match columns {
                        4 => vec2(each, 216.0),
                        _ => vec2(each, 108.0),
                    };
                    for (row, chunk) in entries.chunks(columns).enumerate() {
                        ui.horizontal(|ui| {
                            ui.spacing_mut().item_spacing.x = gap;
                            for (column, entry) in chunk.iter().enumerate() {
                                let index = row * columns + column;
                                let delay = 0.07 * (index + 1) as f64;
                                motion::appear(ui, id(1 + index), delay, |ui| {
                                    let icon = brand::icon(ui.ctx(), entry.info.id);
                                    if app_card(ui, shell, entry, &icon, size).clicked() {
                                        action = Some(Action::Launch(index));
                                    }
                                });
                            }
                        });
                        ui.add_space(gap - 8.0);
                    }
                    ui.add_space(14.0);
                    motion::appear(ui, id(10), 0.3, |ui| {
                        if ui.button(shell.t("Open project…")).clicked() {
                            action = Some(Action::OpenDialog);
                        }
                    });
                    if !recent.is_empty() {
                        ui.add_space(20.0);
                        motion::appear(ui, id(11), 0.36, |ui| {
                            widgets::title(ui, &shell.t("Recent"));
                            for path in recent {
                                if recent_row(ui, path).clicked() {
                                    action = Some(Action::OpenFile(path.clone()));
                                }
                            }
                        });
                    }
                    ui.add_space(22.0);
                    motion::appear(ui, id(12), 0.42, |ui| {
                        widgets::title(ui, &shell.t("Coming soon"));
                        ui.horizontal_wrapped(|ui| {
                            for (name, tint) in PLANNED {
                                egui::Frame::new()
                                    .fill(color(tint).gamma_multiply(0.16))
                                    .corner_radius(20)
                                    .inner_margin(egui::Margin::symmetric(14, 6))
                                    .show(ui, |ui| ui.label(name));
                            }
                        });
                    });
                    ui.add_space(28.0);
                });
            });
        });
    action
}
