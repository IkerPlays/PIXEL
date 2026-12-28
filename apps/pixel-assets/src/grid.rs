//! The library view: location, search and a grid of cards with thumbnails.

use crate::library::Item;
use crate::{App, Filter, Sort};
use egui::{pos2, vec2, Color32, Rect, Sense, Stroke, StrokeKind};
use pixel_media::MediaKind;
use pixel_ui::icons::{icon_button, Icon};
use pixel_ui::{motion, widgets, Shell};

const CARD: egui::Vec2 = vec2(148.0, 148.0);

pub(crate) fn kind_color(kind: MediaKind) -> Color32 {
    match kind {
        MediaKind::Image => Color32::from_rgb(255, 107, 74),
        MediaKind::Audio => Color32::from_rgb(47, 208, 138),
        MediaKind::Video => Color32::from_rgb(80, 140, 255),
        MediaKind::Project => Color32::from_rgb(180, 110, 255),
        MediaKind::Other => Color32::from_gray(140),
    }
}

pub(crate) fn show(app: &mut App, ui: &mut egui::Ui, shell: &mut Shell) {
    ui.add_space(64.0);
    egui::Frame::new()
        .inner_margin(egui::Margin::symmetric(16, 0))
        .show(ui, |ui| {
            ui.horizontal(|ui| {
                let inside = app.folder != app.library.root;
                ui.add_enabled_ui(inside, |ui| {
                    if icon_button(ui, Icon::Up, &shell.t("Back"), false).clicked() {
                        app.folder.pop();
                    }
                });
                let location = app
                    .folder
                    .strip_prefix(&app.library.root)
                    .map(|p| p.display().to_string())
                    .unwrap_or_default();
                ui.label(format!("{} / {location}", shell.t("Library")));
                ui.add(
                    egui::TextEdit::singleline(&mut app.query)
                        .hint_text(shell.t("Search"))
                        .background_color(ui.visuals().widgets.inactive.weak_bg_fill)
                        .margin(egui::Margin::symmetric(12, 7))
                        .desired_width(ui.available_width().min(320.0)),
                );
                let label = |sort| {
                    shell.t(match sort {
                        Sort::Name => "Name",
                        Sort::Size => "Size",
                        Sort::Type => "Type",
                    })
                };
                egui::ComboBox::from_id_salt("pixel-asset-sort")
                    .selected_text(label(app.sort))
                    .show_ui(ui, |ui| {
                        for sort in [Sort::Name, Sort::Size, Sort::Type] {
                            ui.selectable_value(&mut app.sort, sort, label(sort));
                        }
                    });
            });
            ui.add_space(8.0);
            let items = app.visible();
            if items.is_empty() {
                empty(app, ui, shell);
                return;
            }
            egui::ScrollArea::vertical()
                .auto_shrink([false, false])
                .show(ui, |ui| {
                    ui.horizontal_wrapped(|ui| {
                        ui.spacing_mut().item_spacing = vec2(12.0, 12.0);
                        for (i, item) in items.iter().enumerate() {
                            let id = egui::Id::unique(("pixel-asset", &item.path));
                            let delay = i.min(14) as f64 * 0.025;
                            motion::appear(ui, id, delay, |ui| card(app, ui, item));
                        }
                    });
                });
        });
}

fn empty(app: &mut App, ui: &mut egui::Ui, shell: &mut Shell) {
    let searching = !app.query.is_empty() || app.filter != Filter::All;
    ui.vertical_centered(|ui| {
        ui.add_space(ui.available_height() * 0.25);
        let message = if searching {
            "Nothing matches"
        } else {
            "Your library is empty"
        };
        ui.heading(shell.t(message));
        if !searching {
            ui.weak(shell.t("Import images, audio and projects to have them at hand."));
            ui.add_space(8.0);
            if widgets::primary_button(ui, &shell.t("Import files…")).clicked() {
                shell.open_many("import", "Import files…", &[]);
            }
        }
    });
}

fn card(app: &mut App, ui: &mut egui::Ui, item: &Item) {
    let (rect, response) = ui.allocate_exact_size(CARD, Sense::click());
    let selected = app.selected.as_ref() == Some(&item.path);
    response
        .widget_info(|| egui::WidgetInfo::selected(egui::Role::Button, true, selected, &item.name));
    let hover = ui
        .ctx()
        .animate_bool(response.id, response.hovered() || response.has_focus());
    let on = ui.ctx().animate_bool(response.id.with("on"), selected);
    let rect = rect.translate(vec2(0.0, -3.0 * hover));
    let visuals = ui.visuals().clone();
    let accent = visuals.selection.stroke.color;
    ui.painter().rect(
        rect,
        14.0,
        visuals.panel_fill,
        Stroke::new(
            1.0 + on,
            visuals
                .widgets
                .noninteractive
                .bg_stroke
                .color
                .lerp_to_gamma(accent, on.max(hover * 0.6)),
        ),
        StrokeKind::Inside,
    );
    let preview = Rect::from_min_max(rect.min + vec2(8.0, 8.0), rect.max - vec2(8.0, 34.0));
    let color = kind_color(item.kind);
    if let Some(texture) = app.thumbnail(ui.ctx(), item) {
        let size = texture.resolution_vec2();
        let scale = (preview.width() / size.x).min(preview.height() / size.y);
        let image = Rect::from_center_size(preview.center(), size * scale);
        let uv = Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0));
        ui.painter().image(texture.id(), image, uv, Color32::WHITE);
    } else {
        ui.painter()
            .rect_filled(preview, 10.0, color.gamma_multiply(0.14 + 0.08 * hover));
        let label = if item.folder {
            "DIR".to_owned()
        } else {
            item.path
                .extension()
                .map(|e| e.to_string_lossy().to_uppercase())
                .unwrap_or_default()
        };
        ui.painter().text(
            preview.center(),
            egui::Align2::CENTER_CENTER,
            label,
            egui::FontId::new(20.0, pixel_ui::theme::strong_family()),
            if item.folder { accent } else { color },
        );
    }
    ui.painter().with_clip_rect(rect.shrink(8.0)).text(
        pos2(rect.left() + 10.0, rect.bottom() - 18.0),
        egui::Align2::LEFT_CENTER,
        &item.name,
        egui::TextStyle::Small.resolve(ui.style()),
        visuals.text_color(),
    );
    if app.library.meta(&item.path).favorite {
        let star = Rect::from_min_size(rect.right_top() + vec2(-30.0, 8.0), vec2(22.0, 22.0));
        ui.painter()
            .circle_filled(star.center(), 12.0, Color32::from_black_alpha(150));
        pixel_ui::icons::paint(
            ui.painter(),
            star.shrink(3.0),
            Icon::StarFilled,
            Color32::from_rgb(255, 200, 70),
        );
    }
    // Folders open with one click when already selected, or with a double click.
    if item.folder && (response.double_clicked() || (selected && response.clicked())) {
        app.folder = item.path.clone();
        app.selected = None;
    } else if response.clicked() {
        app.select(&item.path);
    }
}
