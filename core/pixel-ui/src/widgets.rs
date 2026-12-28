//! Controls of the design system: slider, color picker and cards.

use crate::theme::{strong_family, CARD_RADIUS};
use egui::epaint::{Mesh, Shadow};
use egui::{
    pos2, vec2, Color32, FontId, Margin, Rect, Response, Sense, Shape, Stroke, StrokeKind, Ui,
};
use std::ops::RangeInclusive;

/// A floating surface that groups related controls.
pub fn card(ui: &Ui) -> egui::Frame {
    let dark = ui.visuals().dark_mode;
    egui::Frame::new()
        .fill(ui.visuals().panel_fill)
        .stroke(ui.visuals().widgets.noninteractive.bg_stroke)
        .corner_radius(CARD_RADIUS)
        .inner_margin(Margin::same(12))
        .shadow(Shadow {
            offset: [0, 6],
            blur: 22,
            spread: 0,
            color: Color32::from_black_alpha(if dark { 70 } else { 18 }),
        })
}

pub fn title(ui: &mut Ui, text: &str) {
    ui.label(egui::RichText::new(text).font(FontId::new(13.0, strong_family())));
}

/// The main action of a dialog, filled with the accent color.
pub fn primary_button(ui: &mut Ui, text: &str) -> Response {
    let accent = ui.visuals().selection.stroke.color;
    let label = egui::RichText::new(text).color(Color32::from_rgb(20, 16, 18));
    ui.add(egui::Button::new(label).fill(accent))
}

/// An on/off option: its label and a sliding switch, clickable as a whole.
pub fn switch(ui: &mut Ui, on: &mut bool, label: impl Into<String>) -> Response {
    let label: String = label.into();
    let track = vec2(32.0, 18.0);
    let gap = 8.0;
    let font = egui::TextStyle::Body.resolve(ui.style());
    let wrap = (ui.available_width() - track.x - gap).max(40.0);
    let text = ui
        .painter()
        .layout(label.clone(), font, ui.visuals().text_color(), wrap);
    let size = vec2(
        track.x + gap + text.size().x,
        text.size().y.max(ui.spacing().interact_size.y),
    );
    let (rect, mut response) = ui.allocate_exact_size(size, Sense::click());
    if response.clicked() {
        *on = !*on;
        response.mark_changed();
    }
    let enabled = ui.is_enabled();
    let selected = *on;
    response.widget_info(|| {
        egui::WidgetInfo::selected(egui::Role::CheckBox, enabled, selected, &label)
    });

    let visuals = ui.visuals();
    let t = ui.ctx().animate_bool(response.id, *on);
    let accent = visuals.selection.stroke.color;
    let off = visuals.widgets.inactive.bg_fill;
    let pill = Rect::from_min_size(pos2(rect.left(), rect.center().y - track.y / 2.0), track);
    let focus = response.hovered() || response.has_focus();
    ui.painter().rect(
        pill,
        track.y / 2.0,
        off.lerp_to_gamma(accent, t),
        Stroke::new(
            1.0,
            if focus {
                accent
            } else {
                visuals.widgets.noninteractive.bg_stroke.color
            },
        ),
        StrokeKind::Inside,
    );
    let knob = pos2(
        egui::lerp(pill.left() + 9.0..=pill.right() - 9.0, t),
        pill.center().y,
    );
    ui.painter().circle_filled(knob, 6.5, Color32::WHITE);
    let at = pos2(pill.right() + gap, rect.center().y - text.size().y / 2.0);
    ui.painter().galley(at, text, Color32::WHITE);
    response
}

/// Label and value above a thin track with a round knob. Arrow keys work when focused.
pub fn slider(
    ui: &mut Ui,
    label: &str,
    value: &mut f32,
    range: RangeInclusive<f32>,
    logarithmic: bool,
    format: impl Fn(f32) -> String,
) -> Response {
    let (lo, hi) = (*range.start(), *range.end());
    let to_t = |v: f32| {
        if logarithmic {
            (v / lo).ln() / (hi / lo).ln()
        } else {
            (v - lo) / (hi - lo)
        }
    };
    let from_t = |t: f32| {
        if logarithmic {
            lo * (hi / lo).powf(t)
        } else {
            lo + t * (hi - lo)
        }
    };
    let width = ui.available_width().min(280.0);
    let height = ui.spacing().interact_size.y + 14.0;
    let (rect, mut response) = ui.allocate_exact_size(vec2(width, height), Sense::click_and_drag());
    let knob = 7.0;
    let track = Rect::from_min_max(
        pos2(rect.left() + knob, rect.bottom() - 12.0),
        pos2(rect.right() - knob, rect.bottom() - 8.0),
    );
    let mut t = to_t(*value).clamp(0.0, 1.0);
    let mut new = None;
    if let Some(p) = response.interact_pointer_pos() {
        new = Some(((p.x - track.left()) / track.width()).clamp(0.0, 1.0));
    }
    if response.has_focus() {
        let step = ui.input(|i| {
            i.num_presses(egui::Key::ArrowRight) as f32 - i.num_presses(egui::Key::ArrowLeft) as f32
        });
        if step != 0.0 {
            new = Some((t + step * 0.02).clamp(0.0, 1.0));
        }
    }
    if let Some(n) = new {
        t = n;
        *value = from_t(n).clamp(lo, hi);
        response.mark_changed();
    }
    let enabled = ui.is_enabled();
    let number = *value as f64;
    response.widget_info(|| egui::WidgetInfo::slider(enabled, number, label));

    let accent = ui.visuals().selection.stroke.color;
    let grow = ui
        .ctx()
        .animate_bool(response.id, response.hovered() || response.dragged());
    let painter = ui.painter();
    let font = egui::TextStyle::Small.resolve(ui.style());
    let muted = ui.visuals().weak_text_color();
    painter.text(
        rect.left_top() + vec2(2.0, 2.0),
        egui::Align2::LEFT_TOP,
        label,
        font.clone(),
        muted,
    );
    painter.text(
        rect.right_top() + vec2(-2.0, 2.0),
        egui::Align2::RIGHT_TOP,
        format(*value),
        font,
        ui.visuals().text_color(),
    );
    painter.rect_filled(track, 2.0, ui.visuals().widgets.inactive.bg_fill);
    let x = track.left() + t * track.width();
    painter.rect_filled(
        Rect::from_min_max(track.min, pos2(x, track.bottom())),
        2.0,
        accent,
    );
    let center = pos2(x, track.center().y);
    painter.circle_filled(
        center,
        knob + 4.0 * grow,
        accent.gamma_multiply(0.22 * grow),
    );
    painter.circle(
        center,
        knob - 1.0 + grow,
        Color32::WHITE,
        Stroke::new(2.0, accent),
    );
    response
}

/// Saturation/value square with a hue bar underneath.
pub fn color_picker(ui: &mut Ui, rgb: &mut [u8; 3]) -> bool {
    let id = ui.scope_id().with("hsv");
    // Hue is remembered so that dragging through black or grey does not lose it.
    let mut hsv = ui
        .data(|d| d.get_temp::<egui::ecolor::Hsva>(id))
        .filter(|h| h.to_srgb() == *rgb)
        .unwrap_or_else(|| egui::ecolor::Hsva::from_srgb(*rgb));
    let width = ui.available_width().min(280.0);
    let mut changed = false;

    let (square, response) = ui.allocate_exact_size(vec2(width, 140.0), Sense::click_and_drag());
    if let Some(p) = response.interact_pointer_pos() {
        hsv.s = ((p.x - square.left()) / square.width()).clamp(0.0, 1.0);
        hsv.v = 1.0 - ((p.y - square.top()) / square.height()).clamp(0.0, 1.0);
        changed = true;
    }
    gradient(ui, square, 16, |x, y| {
        egui::ecolor::Hsva::new(hsv.h, x, 1.0 - y, 1.0).into()
    });
    ui.painter()
        .rect_stroke(square, 6.0, ui.visuals().window_stroke, StrokeKind::Outside);

    let (bar, response) = ui.allocate_exact_size(vec2(width, 16.0), Sense::click_and_drag());
    if let Some(p) = response.interact_pointer_pos() {
        hsv.h = ((p.x - bar.left()) / bar.width()).clamp(0.0, 0.999);
        changed = true;
    }
    gradient(ui, bar, 36, |x, _| {
        egui::ecolor::Hsva::new(x, 0.9, 1.0, 1.0).into()
    });

    let ring = |center, fill: Color32| {
        ui.painter()
            .circle(center, 8.0, fill, Stroke::new(2.5, Color32::WHITE));
        ui.painter()
            .circle_stroke(center, 9.8, Stroke::new(1.0, Color32::from_black_alpha(90)));
    };
    if changed {
        *rgb = hsv.to_srgb();
    }
    let [r, g, b] = *rgb;
    ring(
        pos2(
            square.left() + hsv.s * square.width(),
            square.top() + (1.0 - hsv.v) * square.height(),
        ),
        Color32::from_rgb(r, g, b),
    );
    ring(
        pos2(bar.left() + hsv.h * bar.width(), bar.center().y),
        egui::ecolor::Hsva::new(hsv.h, 0.9, 1.0, 1.0).into(),
    );
    ui.data_mut(|d| d.insert_temp(id, hsv));
    changed
}

fn gradient(ui: &Ui, rect: Rect, steps: u32, color: impl Fn(f32, f32) -> Color32) {
    let mut mesh = Mesh::default();
    let rows = if rect.height() > 30.0 { steps } else { 1 };
    for y in 0..=rows {
        for x in 0..=steps {
            let (u, v) = (x as f32 / steps as f32, y as f32 / rows as f32);
            mesh.colored_vertex(rect.min + rect.size() * vec2(u, v), color(u, v));
        }
    }
    let w = steps + 1;
    for y in 0..rows {
        for x in 0..steps {
            let i = y * w + x;
            mesh.add_triangle(i, i + 1, i + w);
            mesh.add_triangle(i + 1, i + w + 1, i + w);
        }
    }
    ui.painter().add(Shape::mesh(mesh));
}

/// Round color swatch that grows on hover.
pub fn swatch(ui: &mut Ui, color: Color32, selected: bool) -> Response {
    let (rect, response) = ui.allocate_exact_size(vec2(24.0, 24.0), Sense::click());
    let grow = ui.ctx().animate_bool(response.id, response.hovered());
    let painter = ui.painter();
    painter.circle(
        rect.center(),
        9.5 + 2.0 * grow,
        color,
        Stroke::new(1.0, Color32::from_gray(128).gamma_multiply(0.6)),
    );
    if selected {
        painter.circle_stroke(
            rect.center(),
            12.0,
            Stroke::new(2.0, ui.visuals().selection.stroke.color),
        );
    }
    let enabled = ui.is_enabled();
    response.widget_info(|| {
        egui::WidgetInfo::selected(egui::Role::Button, enabled, selected, color.to_hex())
    });
    response
}
