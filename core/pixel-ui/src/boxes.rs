//! A page with boxes on it that can be picked, moved and resized.

use egui::{Pos2, Rect, Sense, Stroke, TextureHandle, Ui, Vec2};

/// Size of the corner that resizes, in screen points.
const HANDLE: f32 = 14.0;
/// The smallest side of a box, in page units.
const SMALLEST: f32 = 24.0;

#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Drag {
    resizing: bool,
    /// A box that is only a handle: moved, never resized or outlined.
    pub bare: Option<usize>,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Outcome {
    /// The box under a click or drag, or `None` for the empty page.
    pub picked: Option<Option<usize>>,
    /// The new position and size of the selected box.
    pub moved: Option<[f32; 4]>,
    /// Where the page is on screen, to draw on top of it.
    pub page: Rect,
}

/// Draws the page as large as fits in `room` and handles the pointer. Boxes are
/// `[x, y, width, height]` in page units; later ones are on top.
pub fn show(
    ui: &mut Ui,
    texture: &TextureHandle,
    page: Vec2,
    room: Vec2,
    boxes: &[[f32; 4]],
    selected: Option<usize>,
    drag: &mut Drag,
) -> Outcome {
    let scale = (room.x / page.x).min(room.y / page.y).max(0.01);
    let (rect, response) = ui.allocate_exact_size(page * scale, Sense::click_and_drag());
    let uv = Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0));
    ui.painter()
        .image(texture.id(), rect, uv, egui::Color32::WHITE);
    let screen = |b: &[f32; 4]| {
        Rect::from_min_size(
            rect.min + Vec2::new(b[0], b[1]) * scale,
            Vec2::new(b[2], b[3]) * scale,
        )
    };
    let corner = |b: &[f32; 4]| Rect::from_center_size(screen(b).max, Vec2::splat(HANDLE));
    let on_top = |at: Pos2| boxes.iter().rposition(|b| screen(b).contains(at));
    let mut outcome = Outcome {
        picked: None,
        moved: None,
        page: rect,
    };
    if response.drag_started() || response.clicked() {
        // Where the press began, not where the pointer has got to.
        let at = ui
            .input(|i| i.pointer.press_origin())
            .or_else(|| response.interact_pointer_pos());
        if let Some(at) = at {
            let handle = selected
                .filter(|i| drag.bare != Some(*i))
                .and_then(|i| boxes.get(i))
                .is_some_and(|b| corner(b).contains(at));
            drag.resizing = handle;
            if !handle {
                outcome.picked = Some(on_top(at));
            }
        }
    }
    let active = outcome.picked.unwrap_or(selected);
    if response.dragged() {
        if let Some(b) = active.and_then(|i| boxes.get(i)) {
            let by = response.drag_delta() / scale;
            let mut b = *b;
            if drag.resizing {
                b[2] = (b[2] + by.x).clamp(SMALLEST, page.x);
                b[3] = (b[3] + by.y).clamp(SMALLEST, page.y);
            } else {
                b[0] = (b[0] + by.x).clamp(-b[2] / 2.0, page.x - b[2] / 2.0);
                b[1] = (b[1] + by.y).clamp(-b[3] / 2.0, page.y - b[3] / 2.0);
            }
            outcome.moved = Some(b);
        }
    }
    if let Some(b) = active
        .filter(|i| drag.bare != Some(*i))
        .and_then(|i| boxes.get(i))
    {
        let accent = ui.visuals().selection.stroke.color;
        let stroke = Stroke::new(2.0, accent);
        ui.painter()
            .rect_stroke(screen(b), 0.0, stroke, egui::StrokeKind::Outside);
        ui.painter().rect_filled(corner(b), 3.0, accent);
    }
    outcome
}
