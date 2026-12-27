//! Shared vector icon set, painted at any resolution (no image files or icon fonts).

use egui::{pos2, vec2, Color32, Painter, Pos2, Rect, Response, Sense, Shape, Stroke, Ui};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Icon {
    Brush,
    Eraser,
    Hand,
    Fit,
    Play,
    Pause,
    Stop,
    Previous,
    Next,
    Plus,
    Minus,
    Trash,
    Copy,
    Up,
    Down,
    Eye,
    EyeOff,
    Undo,
    Redo,
    Scissors,
}

fn paint(p: &Painter, r: Rect, icon: Icon, c: Color32) {
    let at = |x: f32, y: f32| -> Pos2 { pos2(r.left() + x * r.width(), r.top() + y * r.height()) };
    let s = Stroke::new((r.width() * 0.09).max(1.3), c);
    let line = |pts: &[(f32, f32)]| {
        p.add(Shape::line(pts.iter().map(|&(x, y)| at(x, y)).collect(), s));
    };
    let fill = |pts: &[(f32, f32)]| {
        p.add(Shape::convex_polygon(
            pts.iter().map(|&(x, y)| at(x, y)).collect(),
            c,
            Stroke::NONE,
        ));
    };
    match icon {
        Icon::Brush => {
            line(&[(0.9, 0.1), (0.45, 0.55)]);
            p.circle_filled(at(0.28, 0.72), r.width() * 0.19, c);
        }
        Icon::Eraser => {
            line(&[
                (0.6, 0.12),
                (0.9, 0.42),
                (0.45, 0.87),
                (0.15, 0.57),
                (0.6, 0.12),
            ]);
            line(&[(0.35, 0.37), (0.65, 0.67)]);
        }
        Icon::Hand => {
            line(&[(0.5, 0.1), (0.5, 0.9)]);
            line(&[(0.1, 0.5), (0.9, 0.5)]);
            for tip in [
                [(0.38, 0.22), (0.5, 0.08), (0.62, 0.22)],
                [(0.38, 0.78), (0.5, 0.92), (0.62, 0.78)],
                [(0.22, 0.38), (0.08, 0.5), (0.22, 0.62)],
                [(0.78, 0.38), (0.92, 0.5), (0.78, 0.62)],
            ] {
                line(&tip);
            }
        }
        Icon::Fit => {
            for corner in [
                [(0.1, 0.35), (0.1, 0.1), (0.35, 0.1)],
                [(0.65, 0.1), (0.9, 0.1), (0.9, 0.35)],
                [(0.9, 0.65), (0.9, 0.9), (0.65, 0.9)],
                [(0.35, 0.9), (0.1, 0.9), (0.1, 0.65)],
            ] {
                line(&corner);
            }
        }
        Icon::Play => fill(&[(0.25, 0.12), (0.88, 0.5), (0.25, 0.88)]),
        Icon::Pause => {
            fill(&[(0.22, 0.14), (0.42, 0.14), (0.42, 0.86), (0.22, 0.86)]);
            fill(&[(0.58, 0.14), (0.78, 0.14), (0.78, 0.86), (0.58, 0.86)]);
        }
        Icon::Stop => fill(&[(0.2, 0.2), (0.8, 0.2), (0.8, 0.8), (0.2, 0.8)]),
        Icon::Previous => {
            line(&[(0.18, 0.15), (0.18, 0.85)]);
            fill(&[(0.85, 0.15), (0.85, 0.85), (0.3, 0.5)]);
        }
        Icon::Next => {
            line(&[(0.82, 0.15), (0.82, 0.85)]);
            fill(&[(0.15, 0.15), (0.7, 0.5), (0.15, 0.85)]);
        }
        Icon::Plus => {
            line(&[(0.5, 0.15), (0.5, 0.85)]);
            line(&[(0.15, 0.5), (0.85, 0.5)]);
        }
        Icon::Minus => line(&[(0.15, 0.5), (0.85, 0.5)]),
        Icon::Trash => {
            line(&[(0.12, 0.25), (0.88, 0.25)]);
            line(&[(0.38, 0.25), (0.4, 0.1), (0.6, 0.1), (0.62, 0.25)]);
            line(&[(0.22, 0.25), (0.28, 0.9), (0.72, 0.9), (0.78, 0.25)]);
        }
        Icon::Copy => {
            line(&[
                (0.35, 0.35),
                (0.9, 0.35),
                (0.9, 0.9),
                (0.35, 0.9),
                (0.35, 0.35),
            ]);
            line(&[
                (0.35, 0.65),
                (0.1, 0.65),
                (0.1, 0.1),
                (0.65, 0.1),
                (0.65, 0.35),
            ]);
        }
        Icon::Up => line(&[(0.18, 0.65), (0.5, 0.3), (0.82, 0.65)]),
        Icon::Down => line(&[(0.18, 0.35), (0.5, 0.7), (0.82, 0.35)]),
        Icon::Eye | Icon::EyeOff => {
            line(&[
                (0.05, 0.5),
                (0.28, 0.28),
                (0.5, 0.22),
                (0.72, 0.28),
                (0.95, 0.5),
            ]);
            line(&[
                (0.05, 0.5),
                (0.28, 0.72),
                (0.5, 0.78),
                (0.72, 0.72),
                (0.95, 0.5),
            ]);
            p.circle_filled(at(0.5, 0.5), r.width() * 0.13, c);
            if icon == Icon::EyeOff {
                line(&[(0.12, 0.9), (0.88, 0.1)]);
            }
        }
        Icon::Undo => {
            line(&[
                (0.15, 0.38),
                (0.65, 0.38),
                (0.85, 0.56),
                (0.65, 0.78),
                (0.4, 0.78),
            ]);
            line(&[(0.36, 0.16), (0.14, 0.38), (0.36, 0.6)]);
        }
        Icon::Redo => {
            line(&[
                (0.85, 0.38),
                (0.35, 0.38),
                (0.15, 0.56),
                (0.35, 0.78),
                (0.6, 0.78),
            ]);
            line(&[(0.64, 0.16), (0.86, 0.38), (0.64, 0.6)]);
        }
        Icon::Scissors => {
            line(&[(0.85, 0.1), (0.33, 0.68)]);
            line(&[(0.15, 0.1), (0.67, 0.68)]);
            p.circle_stroke(at(0.25, 0.78), r.width() * 0.13, s);
            p.circle_stroke(at(0.75, 0.78), r.width() * 0.13, s);
        }
    }
}

/// Toolbar button with an icon; `label` is the tooltip and accessibility name.
pub fn icon_button(ui: &mut Ui, icon: Icon, label: &str, selected: bool) -> Response {
    let side = ui.spacing().interact_size.y.max(28.0);
    let (rect, response) = ui.allocate_exact_size(vec2(side, side), Sense::click());
    let enabled = ui.is_enabled();
    response
        .widget_info(|| egui::WidgetInfo::selected(egui::Role::Button, enabled, selected, label));
    let visuals = ui.style().interact_selectable(&response, selected);
    ui.painter().rect(
        rect,
        visuals.corner_radius,
        visuals.weak_bg_fill,
        visuals.bg_stroke,
        egui::StrokeKind::Inside,
    );
    let color = if enabled {
        ui.visuals().text_color()
    } else {
        ui.visuals().weak_text_color()
    };
    paint(ui.painter(), rect.shrink(side * 0.24), icon, color);
    response.on_hover_text(label)
}
