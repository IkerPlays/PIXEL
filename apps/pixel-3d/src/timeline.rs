//! The animation bar: playhead and the keyframes of the selected object.

use crate::scene::Object;
use egui::{pos2, vec2, Sense, Stroke};
use pixel_core::timecode;

/// Height of the bar in points.
pub(crate) const HEIGHT: f32 = 46.0;

/// Draws the track and lets the user scrub. Returns true if the time was chosen.
pub(crate) fn show(
    ui: &mut egui::Ui,
    time: &mut f32,
    duration: f32,
    object: Option<&Object>,
) -> bool {
    let (area, response) = ui.allocate_exact_size(
        vec2(ui.available_width(), ui.available_height().max(24.0)),
        Sense::click_and_drag(),
    );
    let track = area.shrink2(vec2(12.0, 0.0));
    let visuals = ui.visuals().clone();
    let accent = visuals.selection.stroke.color;
    let painter = ui.painter();
    let middle = track.center().y;
    painter.hline(
        track.x_range(),
        middle,
        Stroke::new(3.0, visuals.widgets.inactive.bg_fill),
    );
    let x = |t: f32| track.left() + t / duration * track.width();
    // A tick per second, fewer for long animations.
    let step = (duration / 20.0).ceil().max(1.0);
    let mut t = 0.0;
    while t <= duration {
        painter.vline(
            x(t),
            middle - 4.0..=middle + 4.0,
            Stroke::new(1.0, visuals.weak_text_color()),
        );
        t += step;
    }
    for key in object.iter().flat_map(|o| &o.keys) {
        let centre = pos2(x(key.time.min(duration)), middle);
        painter.add(egui::Shape::convex_polygon(
            vec![
                centre + vec2(0.0, -7.0),
                centre + vec2(7.0, 0.0),
                centre + vec2(0.0, 7.0),
                centre + vec2(-7.0, 0.0),
            ],
            accent,
            Stroke::new(1.0, visuals.extreme_bg_color),
        ));
    }
    painter.vline(
        x(*time),
        area.y_range(),
        Stroke::new(2.0, visuals.text_color()),
    );
    painter.text(
        pos2(x(*time) + 6.0, area.top()),
        egui::Align2::LEFT_TOP,
        timecode(f64::from(*time)),
        egui::FontId::proportional(11.0),
        visuals.weak_text_color(),
    );
    let Some(p) = response.interact_pointer_pos() else {
        return false;
    };
    let mut chosen = ((p.x - track.left()) / track.width() * duration).clamp(0.0, duration);
    // Stick to keyframes and tenths of a second.
    let near = 8.0 / track.width() * duration;
    chosen = object
        .iter()
        .flat_map(|o| &o.keys)
        .map(|k| k.time)
        .find(|k| (k - chosen).abs() < near)
        .unwrap_or((chosen * 10.0).round() / 10.0);
    *time = chosen.min(duration);
    true
}
