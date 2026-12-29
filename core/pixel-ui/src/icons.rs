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
    Folder,
    Import,
    Star,
    StarFilled,
    Fill,
    Picker,
    Line,
    Square,
    Circle,
    Key,
    KeyFilled,
    Orbit,
    Rotate,
    Cube,
    Bone,
    Home,
    Grid,
    Search,
    Pointer,
    Node,
    Pen,
    Hexagon,
    FlipHorizontal,
    FlipVertical,
    MergeDown,
    Marquee,
}

/// Draws an icon inside `r`.
pub fn paint(p: &Painter, r: Rect, icon: Icon, c: Color32) {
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
        Icon::FlipHorizontal => {
            line(&[(0.5, 0.06), (0.5, 0.94)]);
            line(&[(0.34, 0.26), (0.06, 0.74), (0.34, 0.74), (0.34, 0.26)]);
            fill(&[(0.66, 0.26), (0.94, 0.74), (0.66, 0.74)]);
        }
        Icon::FlipVertical => {
            line(&[(0.06, 0.5), (0.94, 0.5)]);
            line(&[(0.26, 0.34), (0.74, 0.06), (0.74, 0.34), (0.26, 0.34)]);
            fill(&[(0.26, 0.66), (0.74, 0.94), (0.74, 0.66)]);
        }
        Icon::MergeDown => {
            line(&[(0.5, 0.06), (0.5, 0.56)]);
            line(&[(0.3, 0.38), (0.5, 0.58), (0.7, 0.38)]);
            line(&[(0.12, 0.64), (0.12, 0.9), (0.88, 0.9), (0.88, 0.64)]);
        }
        Icon::Home => {
            line(&[(0.08, 0.5), (0.5, 0.12), (0.92, 0.5)]);
            line(&[(0.2, 0.42), (0.2, 0.88), (0.8, 0.88), (0.8, 0.42)]);
            line(&[(0.4, 0.88), (0.4, 0.62), (0.6, 0.62), (0.6, 0.88)]);
        }
        Icon::Grid => {
            for (x, y) in [(0.1, 0.1), (0.56, 0.1), (0.1, 0.56), (0.56, 0.56)] {
                let (a, b) = (x + 0.34, y + 0.34);
                line(&[(x, y), (a, y), (a, b), (x, b), (x, y)]);
            }
        }
        Icon::Pointer => line(&[
            (0.22, 0.08),
            (0.22, 0.82),
            (0.42, 0.64),
            (0.55, 0.92),
            (0.68, 0.86),
            (0.55, 0.59),
            (0.82, 0.57),
            (0.22, 0.08),
        ]),
        Icon::Node => {
            line(&[(0.14, 0.82), (0.3, 0.3), (0.82, 0.18)]);
            for (x, y) in [(0.14, 0.82), (0.82, 0.18)] {
                p.circle_filled(at(x, y), r.width() * 0.11, c);
            }
            line(&[
                (0.18, 0.18),
                (0.42, 0.18),
                (0.42, 0.42),
                (0.18, 0.42),
                (0.18, 0.18),
            ]);
        }
        Icon::Pen => {
            line(&[
                (0.5, 0.06),
                (0.8, 0.56),
                (0.66, 0.8),
                (0.34, 0.8),
                (0.2, 0.56),
                (0.5, 0.06),
            ]);
            line(&[(0.5, 0.06), (0.5, 0.5)]);
            line(&[(0.34, 0.94), (0.66, 0.94)]);
        }
        Icon::Hexagon => line(&[
            (0.5, 0.06),
            (0.89, 0.28),
            (0.89, 0.72),
            (0.5, 0.94),
            (0.11, 0.72),
            (0.11, 0.28),
            (0.5, 0.06),
        ]),
        Icon::Search => {
            p.circle_stroke(at(0.42, 0.42), r.width() * 0.32, s);
            line(&[(0.66, 0.66), (0.92, 0.92)]);
        }
        Icon::Folder => {
            line(&[
                (0.08, 0.82),
                (0.08, 0.2),
                (0.4, 0.2),
                (0.52, 0.34),
                (0.92, 0.34),
                (0.92, 0.82),
                (0.08, 0.82),
            ]);
        }
        Icon::Import => {
            line(&[(0.5, 0.08), (0.5, 0.62)]);
            line(&[(0.28, 0.42), (0.5, 0.64), (0.72, 0.42)]);
            line(&[(0.1, 0.68), (0.1, 0.9), (0.9, 0.9), (0.9, 0.68)]);
        }
        Icon::Star | Icon::StarFilled => {
            let points: Vec<(f32, f32)> = (0..=10)
                .map(|i| {
                    let angle = i as f32 * std::f32::consts::PI / 5.0;
                    let radius = if i % 2 == 0 { 0.47 } else { 0.21 };
                    (0.5 + radius * angle.sin(), 0.52 - radius * angle.cos())
                })
                .collect();
            if icon == Icon::StarFilled {
                for tip in points.windows(3).step_by(2) {
                    fill(&[tip[0], tip[1], tip[2]]);
                }
                let inner: Vec<_> = points.iter().copied().skip(1).step_by(2).collect();
                fill(&inner);
            }
            line(&points);
        }
        Icon::Brush => {
            line(&[(0.9, 0.1), (0.45, 0.55)]);
            p.circle_filled(at(0.28, 0.72), r.width() * 0.19, c);
        }
        Icon::Key | Icon::KeyFilled => {
            let diamond = [(0.5, 0.1), (0.9, 0.5), (0.5, 0.9), (0.1, 0.5), (0.5, 0.1)];
            if icon == Icon::KeyFilled {
                fill(&diamond[..4]);
            }
            line(&diamond);
        }
        Icon::Orbit => {
            p.circle_filled(at(0.5, 0.5), r.width() * 0.16, c);
            let ring: Vec<(f32, f32)> = (0..=24)
                .map(|i| {
                    let a = i as f32 / 24.0 * std::f32::consts::TAU;
                    let (x, y) = (0.46 * a.cos(), 0.19 * a.sin());
                    (0.5 + x * 0.87 - y * 0.5, 0.5 + x * 0.5 + y * 0.87)
                })
                .collect();
            line(&ring);
        }
        Icon::Rotate => {
            let arc: Vec<(f32, f32)> = (0..=20)
                .map(|i| {
                    let a = i as f32 / 20.0 * 4.9 + 0.2;
                    (0.5 + 0.36 * a.cos(), 0.5 + 0.36 * a.sin())
                })
                .collect();
            line(&arc);
            line(&[(0.96, 0.4), (0.84, 0.57), (0.68, 0.42)]);
        }
        Icon::Cube => {
            line(&[
                (0.5, 0.08),
                (0.9, 0.29),
                (0.9, 0.73),
                (0.5, 0.94),
                (0.1, 0.73),
                (0.1, 0.29),
                (0.5, 0.08),
            ]);
            line(&[(0.1, 0.29), (0.5, 0.5), (0.9, 0.29)]);
            line(&[(0.5, 0.5), (0.5, 0.94)]);
        }
        Icon::Bone => {
            line(&[(0.3, 0.7), (0.7, 0.3)]);
            for (x, y) in [(0.14, 0.72), (0.28, 0.86), (0.72, 0.14), (0.86, 0.28)] {
                p.circle_filled(at(x, y), r.width() * 0.11, c);
            }
        }
        Icon::Fill => {
            // A tipped bucket and a drop.
            line(&[
                (0.42, 0.12),
                (0.8, 0.5),
                (0.45, 0.86),
                (0.08, 0.5),
                (0.42, 0.16),
            ]);
            line(&[(0.1, 0.5), (0.78, 0.5)]);
            p.circle_filled(at(0.86, 0.78), r.width() * 0.11, c);
        }
        Icon::Picker => {
            line(&[(0.14, 0.86), (0.62, 0.38)]);
            line(&[(0.5, 0.26), (0.74, 0.5)]);
            p.circle_filled(at(0.74, 0.26), r.width() * 0.17, c);
        }
        Icon::Line => line(&[(0.12, 0.88), (0.88, 0.12)]),
        Icon::Square => line(&[
            (0.12, 0.18),
            (0.88, 0.18),
            (0.88, 0.82),
            (0.12, 0.82),
            (0.12, 0.18),
        ]),
        Icon::Marquee => {
            for side in [
                [(0.12, 0.34), (0.12, 0.18), (0.3, 0.18)],
                [(0.7, 0.18), (0.88, 0.18), (0.88, 0.34)],
                [(0.88, 0.66), (0.88, 0.82), (0.7, 0.82)],
                [(0.3, 0.82), (0.12, 0.82), (0.12, 0.66)],
            ] {
                line(&side);
            }
            line(&[(0.43, 0.18), (0.57, 0.18)]);
            line(&[(0.43, 0.82), (0.57, 0.82)]);
        }
        Icon::Circle => {
            p.circle_stroke(at(0.5, 0.5), r.width() * 0.4, s);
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
    let side = ui.spacing().interact_size.y.max(32.0);
    let (rect, response) = ui.allocate_exact_size(vec2(side, side), Sense::click());
    let enabled = ui.is_enabled();
    response
        .widget_info(|| egui::WidgetInfo::selected(egui::Role::Button, enabled, selected, label));
    let ctx = ui.ctx();
    let hover = ctx.animate_bool(response.id.with("hover"), response.hovered() && enabled);
    let on = ctx.animate_bool(response.id.with("on"), selected);
    let press = ctx.animate_bool_with_time(
        response.id.with("press"),
        response.is_pointer_button_down_on(),
        ui.style().animation_time * 0.4,
    );
    let visuals = ui.visuals();
    let accent = visuals.selection.stroke.color;
    let background = rect.shrink(1.5 * press);
    ui.painter().rect_filled(
        background,
        10.0,
        visuals
            .widgets
            .hovered
            .weak_bg_fill
            .gamma_multiply(hover * (1.0 - on)),
    );
    ui.painter()
        .rect_filled(background, 10.0, accent.gamma_multiply(on));
    crate::motion::ripple(ui, &response, background, visuals.text_color());
    let base = if !enabled {
        visuals.weak_text_color().gamma_multiply(0.6)
    } else {
        visuals.text_color()
    };
    let color = base.lerp_to_gamma(Color32::from_rgb(20, 16, 18), on);
    paint(
        ui.painter(),
        rect.shrink(side * (0.27 - 0.015 * hover)),
        icon,
        color,
    );
    response.on_hover_text(label)
}

/// Exclusive tools with one highlight that slides from the old choice to the new one.
pub fn tool_group(ui: &mut Ui, tools: &[(Icon, String)], selected: usize) -> Option<usize> {
    let side = ui.spacing().interact_size.y.max(32.0);
    let gap = 4.0;
    let size = vec2((side + gap) * tools.len() as f32 - gap, side);
    let (area, _) = ui.allocate_exact_size(size, Sense::hover());
    let x = ui.ctx().animate_value_with_time(
        ui.scope_id().with("tool-x"),
        selected as f32,
        ui.style().animation_time,
    );
    let accent = ui.visuals().selection.stroke.color;
    let pill = Rect::from_min_size(area.min + vec2(x * (side + gap), 0.0), vec2(side, side));
    ui.painter().rect_filled(pill, 10.0, accent);
    let mut chosen = None;
    for (i, (icon, label)) in tools.iter().enumerate() {
        let rect = Rect::from_min_size(
            area.min + vec2(i as f32 * (side + gap), 0.0),
            vec2(side, side),
        );
        let response = ui.interact(rect, ui.scope_id().with(("tool", i)), Sense::click());
        let active = i == selected;
        response
            .widget_info(|| egui::WidgetInfo::selected(egui::Role::Button, true, active, label));
        let hover = ui.ctx().animate_bool(response.id, response.hovered());
        if !active {
            ui.painter().rect_filled(
                rect,
                10.0,
                ui.visuals()
                    .widgets
                    .hovered
                    .weak_bg_fill
                    .gamma_multiply(hover),
            );
        }
        crate::motion::ripple(ui, &response, rect, ui.visuals().text_color());
        // The icon darkens as the highlight arrives under it.
        let under = (1.0 - (x - i as f32).abs()).clamp(0.0, 1.0);
        let color = ui
            .visuals()
            .text_color()
            .lerp_to_gamma(Color32::from_rgb(20, 16, 18), under);
        paint(
            ui.painter(),
            rect.shrink(side * (0.27 - 0.02 * hover)),
            *icon,
            color,
        );
        if response.on_hover_text(label).clicked() {
            chosen = Some(i);
        }
    }
    chosen
}
