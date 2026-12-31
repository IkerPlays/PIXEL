//! The pieces the start screen is built from.

use egui::epaint::{Mesh, Shadow};
use egui::{pos2, vec2, Align2, Color32, FontId, Rect, Sense, Shape, Stroke, StrokeKind};
use pixel_ui::icons::{self, Icon};
use pixel_ui::{motion, theme};

pub(crate) enum Picture {
    Image(egui::TextureHandle),
    Icon(Icon),
}

fn full_uv() -> Rect {
    Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0))
}

fn image(painter: &egui::Painter, icon: &egui::TextureHandle, rect: Rect) {
    painter.image(icon.id(), rect, full_uv(), Color32::WHITE);
}

/// The background of raised things.
fn card_fill(ui: &egui::Ui) -> Color32 {
    if ui.visuals().dark_mode {
        Color32::from_rgb(29, 29, 31)
    } else {
        Color32::WHITE
    }
}

fn outline(ui: &egui::Ui, hover: f32) -> Stroke {
    let base = ui.visuals().widgets.noninteractive.bg_stroke.color;
    let lit = ui.visuals().weak_text_color();
    Stroke::new(1.0, base.lerp_to_gamma(lit, hover))
}

/// A clickable area with a name for accessibility and its hover amount.
fn clickable(ui: &mut egui::Ui, size: egui::Vec2, name: &str) -> (Rect, egui::Response, f32) {
    let (rect, response) = ui.allocate_exact_size(size, Sense::click());
    response.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, name));
    let over = response.hovered() || response.has_focus();
    let hover = ui.ctx().animate_bool(response.id, over);
    let response = response.on_hover_cursor(egui::CursorIcon::PointingHand);
    (rect, response, hover)
}

/// Text cut with an ellipsis when it does not fit in `width`.
fn line(
    ui: &egui::Ui,
    text: &str,
    font: FontId,
    color: Color32,
    width: f32,
) -> std::sync::Arc<egui::Galley> {
    let mut job = egui::text::LayoutJob::simple_singleline(text.to_owned(), font, color);
    job.wrap = egui::text::TextWrapping::truncate_at_width(width.max(0.0));
    ui.painter().layout_job(job)
}

pub(crate) fn heading(ui: &mut egui::Ui, text: &str) {
    ui.label(
        egui::RichText::new(text)
            .family(theme::strong_family())
            .size(17.0),
    );
    ui.add_space(6.0);
}

/// A rounded button; `filled` ones use the accent color.
pub(crate) fn pill(ui: &mut egui::Ui, text: &str, filled: bool) -> egui::Response {
    let accent = ui.visuals().selection.stroke.color;
    let label = egui::RichText::new(text).family(theme::strong_family());
    let button = if filled {
        egui::Button::new(label.color(Color32::WHITE)).fill(accent)
    } else {
        egui::Button::new(label)
            .fill(Color32::TRANSPARENT)
            .stroke(Stroke::new(1.5, ui.visuals().weak_text_color()))
    };
    ui.add(button.corner_radius(18).min_size(vec2(34.0, 32.0)))
}

/// Three soft lights that wander slowly behind the top of the screen.
pub(crate) fn backdrop(ui: &egui::Ui, rect: Rect, colors: [[u8; 3]; 3]) {
    let time = if ui.style().animation_time <= 0.0 {
        0.0
    } else {
        ui.ctx()
            .request_repaint_after(std::time::Duration::from_millis(33));
        ui.input(|i| i.time) as f32
    };
    let strength = if ui.visuals().dark_mode { 0.2 } else { 0.24 };
    for (i, [r, g, b]) in colors.into_iter().enumerate() {
        let phase = i as f32 * 2.1;
        let center = rect.min
            + rect.size()
                * vec2(
                    0.15 + 0.3 * i as f32 + 0.1 * (time * 0.17 + phase).sin(),
                    0.25 + 0.12 * (time * 0.13 + phase * 1.7).cos(),
                );
        let tint = Color32::from_rgb(r, g, b).gamma_multiply(strength);
        let mut mesh = Mesh::default();
        mesh.colored_vertex(center, tint);
        const SIDES: u32 = 40;
        for k in 0..=SIDES {
            let angle = k as f32 / SIDES as f32 * std::f32::consts::TAU;
            mesh.colored_vertex(
                center + vec2(angle.cos() * rect.width() * 0.34, angle.sin() * 250.0),
                Color32::TRANSPARENT,
            );
        }
        for k in 1..=SIDES {
            mesh.add_triangle(0, k, k + 1);
        }
        ui.painter().with_clip_rect(rect).add(Shape::mesh(mesh));
    }
}

/// The wide rounded search field, centered.
pub(crate) fn search_bar(ui: &mut egui::Ui, hint: &str, text: &mut String) {
    let width = ui.available_width().min(560.0);
    let (row, _) = ui.allocate_exact_size(vec2(ui.available_width(), 42.0), Sense::hover());
    let rect = Rect::from_center_size(row.center(), vec2(width, 42.0));
    ui.painter().rect(
        rect,
        21.0,
        card_fill(ui),
        outline(ui, 0.3),
        StrokeKind::Inside,
    );
    let glass = Rect::from_center_size(pos2(rect.left() + 26.0, rect.center().y), vec2(17.0, 17.0));
    icons::paint(
        ui.painter(),
        glass,
        Icon::Search,
        ui.visuals().weak_text_color(),
    );
    let field = Rect::from_min_max(
        pos2(rect.left() + 46.0, rect.top() + 6.0),
        pos2(rect.right() - 18.0, rect.bottom() - 6.0),
    );
    ui.put(
        field,
        egui::TextEdit::singleline(text)
            .hint_text(hint)
            .frame(egui::Frame::NONE)
            .align(egui::Align2::LEFT_CENTER),
    );
}

/// An entry of the side bar: icon in a rounded square with its name below.
pub(crate) fn rail_item(
    ui: &mut egui::Ui,
    icon: Icon,
    name: &str,
    selected: bool,
) -> egui::Response {
    let (rect, response, hover) = clickable(ui, vec2(ui.available_width(), 62.0), name);
    let on = ui.ctx().animate_bool(response.id.with("on"), selected);
    let square = Rect::from_center_size(pos2(rect.center().x, rect.top() + 19.0), vec2(36.0, 36.0));
    let text = ui.visuals().text_color();
    let surface = if ui.visuals().dark_mode {
        Color32::WHITE
    } else {
        Color32::BLACK
    };
    ui.painter()
        .rect_filled(square, 10.0, surface.gamma_multiply(0.07 * hover));
    // The chosen entry is inverted.
    ui.painter()
        .rect_filled(square, 10.0, text.gamma_multiply(on));
    let ink = if on > 0.5 { card_fill(ui) } else { text };
    icons::paint(ui.painter(), square.shrink(9.0), icon, ink);
    ui.painter().text(
        pos2(rect.center().x, square.bottom() + 11.0),
        Align2::CENTER_CENTER,
        name,
        FontId::proportional(12.0),
        text,
    );
    response
}

/// A large application icon with its name, which grows under the pointer.
pub(crate) fn shortcut(ui: &mut egui::Ui, picture: Picture, name: &str) -> egui::Response {
    let (rect, response, hover) = clickable(ui, vec2(84.0, 90.0), name);
    let square = Rect::from_center_size(pos2(rect.center().x, rect.top() + 32.0), vec2(56.0, 56.0))
        .translate(vec2(0.0, -3.0 * hover));
    match picture {
        Picture::Image(texture) => image(ui.painter(), &texture, square.expand(3.0 * hover)),
        Picture::Icon(icon) => {
            ui.painter().rect_filled(square, 12.0, card_fill(ui));
            icons::paint(
                ui.painter(),
                square.shrink(18.0),
                icon,
                ui.visuals().text_color(),
            );
        }
    }
    motion::ripple(ui, &response, square, ui.visuals().text_color());
    let galley = line(
        ui,
        name,
        FontId::proportional(13.0),
        ui.visuals().text_color(),
        rect.width(),
    );
    let at = pos2(rect.center().x - galley.size().x / 2.0, rect.top() + 68.0);
    ui.painter().galley(at, galley, Color32::WHITE);
    response
}

/// A card presenting a feature, with a button to try it.
pub(crate) fn suggestion(
    ui: &mut egui::Ui,
    icon: &egui::TextureHandle,
    title: &str,
    text: &str,
    open: &str,
) -> bool {
    let (rect, _) = ui.allocate_exact_size(vec2(300.0, 184.0), Sense::hover());
    let hover = ui.ctx().animate_bool(
        ui.scope_id().with(("suggestion", title)),
        ui.rect_contains_pointer(rect),
    );
    let painter = ui.painter().clone();
    painter.rect(
        rect,
        12.0,
        card_fill(ui),
        outline(ui, hover),
        StrokeKind::Inside,
    );
    image(
        &painter,
        icon,
        Rect::from_min_size(rect.min + vec2(18.0, 18.0), vec2(38.0, 38.0)),
    );
    let strong = FontId::new(15.0, theme::strong_family());
    let ink = ui.visuals().text_color();
    let header = painter.layout(title.to_owned(), strong, ink, rect.width() - 84.0);
    let y = rect.top() + 37.0 - header.size().y / 2.0;
    painter.galley(pos2(rect.left() + 68.0, y), header, ink);
    let body = painter.layout(
        text.to_owned(),
        FontId::proportional(13.0),
        ui.visuals().weak_text_color(),
        rect.width() - 36.0,
    );
    painter.galley(rect.min + vec2(18.0, 70.0), body, ink);
    let corner = Rect::from_min_max(
        pos2(rect.left() + 18.0, rect.bottom() - 48.0),
        rect.max - vec2(16.0, 14.0),
    );
    let mut child = ui.new_child(
        egui::UiBuilder::new()
            .max_rect(corner)
            .id_salt(title)
            .layout(egui::Layout::right_to_left(egui::Align::Center)),
    );
    pill(&mut child, open, false).clicked()
}

/// A recent project: a preview area with the application's icon and the file name.
pub(crate) fn recent_card(
    ui: &mut egui::Ui,
    icon: &egui::TextureHandle,
    name: &str,
) -> egui::Response {
    let (rect, response, hover) = clickable(ui, vec2(172.0, 136.0), name);
    let rect = rect.translate(vec2(0.0, -3.0 * hover));
    ui.painter().rect(
        rect,
        12.0,
        card_fill(ui),
        outline(ui, hover),
        StrokeKind::Inside,
    );
    let middle = pos2(rect.center().x, rect.top() + 52.0);
    image(
        ui.painter(),
        icon,
        Rect::from_center_size(middle, vec2(48.0, 48.0)),
    );
    let ink = ui.visuals().text_color();
    let galley = line(
        ui,
        name,
        FontId::proportional(13.0),
        ink,
        rect.width() - 24.0,
    );
    ui.painter()
        .galley(pos2(rect.left() + 12.0, rect.bottom() - 30.0), galley, ink);
    response
}

/// A full width row with an icon, two lines and a button.
pub(crate) fn list_row(
    ui: &mut egui::Ui,
    icon: &egui::TextureHandle,
    title: &str,
    about: &str,
    open: &str,
) -> bool {
    let (rect, response, hover) = clickable(ui, vec2(ui.available_width(), 68.0), title);
    let painter = ui.painter().clone();
    painter.add(
        Shadow {
            offset: [0, 4],
            blur: 16,
            spread: 0,
            color: Color32::BLACK.gamma_multiply(0.2 * hover),
        }
        .as_shape(rect, 12.0),
    );
    painter.rect(
        rect,
        12.0,
        card_fill(ui),
        outline(ui, hover),
        StrokeKind::Inside,
    );
    image(
        &painter,
        icon,
        Rect::from_min_size(rect.min + vec2(14.0, 12.0), vec2(44.0, 44.0)),
    );
    let wide = rect.width() > 420.0;
    let room = rect.width() - if wide { 170.0 } else { 86.0 };
    let ink = ui.visuals().text_color();
    let strong = FontId::new(15.0, theme::strong_family());
    let name = line(ui, title, strong, ink, room);
    painter.galley(rect.min + vec2(72.0, 14.0), name, ink);
    let weak = ui.visuals().weak_text_color();
    let second = line(ui, about, FontId::proportional(12.5), weak, room);
    painter.galley(rect.min + vec2(72.0, 38.0), second, weak);
    let mut clicked = response.clicked();
    if wide {
        let corner = Rect::from_min_max(
            pos2(rect.right() - 90.0, rect.top()),
            pos2(rect.right() - 14.0, rect.bottom()),
        );
        let mut child = ui.new_child(
            egui::UiBuilder::new()
                .max_rect(corner)
                .id_salt(response.id)
                .layout(egui::Layout::right_to_left(egui::Align::Center)),
        );
        clicked |= pill(&mut child, open, false).clicked();
    }
    ui.add_space(4.0);
    clicked
}

/// A row of the right column.
pub(crate) fn info_row(ui: &mut egui::Ui, icon: Icon, title: &str, about: &str) -> egui::Response {
    let room = ui.available_width() - 62.0;
    let weak = ui.visuals().weak_text_color();
    // Some languages need two lines for the description.
    let mut job =
        egui::text::LayoutJob::simple(about.into(), FontId::proportional(12.0), weak, room);
    job.wrap.max_rows = 2;
    let second = ui.painter().layout_job(job);
    let height = (second.size().y + 35.0).max(50.0);
    let (rect, response, hover) = clickable(ui, vec2(ui.available_width(), height), title);
    let ink = ui.visuals().text_color();
    ui.painter()
        .rect_filled(rect, 10.0, card_fill(ui).gamma_multiply(hover));
    let square = Rect::from_min_size(rect.min + vec2(4.0, 6.0), vec2(38.0, 38.0));
    ui.painter().rect_filled(square, 8.0, card_fill(ui));
    icons::paint(ui.painter(), square.shrink(10.0), icon, ink);
    let width = rect.width() - 62.0;
    let strong = FontId::new(14.0, theme::strong_family());
    let name = line(ui, title, strong, ink, width);
    ui.painter().galley(rect.min + vec2(54.0, 8.0), name, ink);
    ui.painter()
        .galley(rect.min + vec2(54.0, 28.0), second, weak);
    response
}

/// The color behind the start screen.
pub(super) fn surface(ui: &egui::Ui) -> Color32 {
    if ui.visuals().dark_mode {
        Color32::from_rgb(18, 18, 19)
    } else {
        Color32::from_rgb(244, 244, 247)
    }
}

/// Blends one side of `view` into the background.
pub(super) fn fade_edge(ui: &egui::Ui, view: Rect, right: bool) {
    let solid = surface(ui);
    let width = 56.0;
    let (from, to) = if right {
        (view.right() - width, view.right())
    } else {
        (view.left() + width, view.left())
    };
    let mut mesh = Mesh::default();
    for (x, color) in [(from, Color32::TRANSPARENT), (to, solid)] {
        mesh.colored_vertex(egui::pos2(x, view.top()), color);
        mesh.colored_vertex(egui::pos2(x, view.bottom()), color);
    }
    mesh.add_triangle(0, 1, 2);
    mesh.add_triangle(1, 3, 2);
    ui.painter().add(mesh);
}
