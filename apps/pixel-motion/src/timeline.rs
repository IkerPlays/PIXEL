//! One row per layer with its keyframes, and the playhead.

use crate::scene::Scene;
use egui::{pos2, vec2, Rect, Sense, Stroke};
use pixel_ui::media::ruler;

const ROW: f32 = 30.0;
const PAD: f32 = 8.0;

/// The keyframe instant being dragged: layer and its time.
#[derive(Default)]
pub(crate) struct Rows {
    drag: Option<(usize, f32)>,
}

impl Rows {
    pub(crate) fn show(
        &mut self,
        ui: &mut egui::Ui,
        scene: &mut Scene,
        selected: &mut Option<usize>,
        time: &mut f32,
    ) {
        let accent = ui.visuals().selection.stroke.color;
        egui::ScrollArea::vertical()
            .auto_shrink([false, false])
            .scroll_source(
                egui::scroll_area::ScrollSource::SCROLL_BAR
                    | egui::scroll_area::ScrollSource::MOUSE_WHEEL,
            )
            .show(ui, |ui| {
                let width = ui.available_width() - 2.0 * PAD;
                let pps = (width / scene.duration).max(1.0);
                if let Some(t) = ruler(ui, PAD, pps, width + 2.0 * PAD) {
                    *time = (t as f32).clamp(0.0, scene.duration);
                }
                let (area, _) = ui.allocate_exact_size(
                    vec2(width + 2.0 * PAD, scene.layers.len().max(1) as f32 * ROW),
                    Sense::hover(),
                );
                let left = area.left() + PAD;
                let visuals = ui.visuals().clone();
                // Top layer first, as in the layer list.
                for (row, index) in (0..scene.layers.len()).rev().enumerate() {
                    let top = area.top() + row as f32 * ROW;
                    let lane = Rect::from_min_size(pos2(left, top + 2.0), vec2(width, ROW - 4.0));
                    let id = ui.scope_id().with(("row", index));
                    let response = ui.interact(lane, id, Sense::click());
                    if response.clicked() {
                        *selected = Some(index);
                        if let Some(p) = response.interact_pointer_pos() {
                            *time = ((p.x - left) / pps).clamp(0.0, scene.duration);
                        }
                    }
                    let fill = if *selected == Some(index) {
                        accent.gamma_multiply(0.22)
                    } else {
                        visuals.faint_bg_color.gamma_multiply(0.6)
                    };
                    ui.painter().rect_filled(lane, 8.0, fill);
                    ui.painter().text(
                        lane.left_center() + vec2(8.0, 0.0),
                        egui::Align2::LEFT_CENTER,
                        &scene.layers[index].name,
                        egui::FontId::proportional(11.0),
                        visuals.weak_text_color(),
                    );
                    let mut instants: Vec<f32> = scene.layers[index]
                        .channels
                        .iter()
                        .flat_map(|c| c.keys.iter().map(|k| k.time))
                        .collect();
                    instants.sort_by(f32::total_cmp);
                    instants.dedup_by(|a, b| (*a - *b).abs() < crate::scene::SAME_TIME);
                    for (n, instant) in instants.into_iter().enumerate() {
                        let centre = pos2(left + instant * pps, lane.center().y);
                        let touch = Rect::from_center_size(centre, vec2(20.0, ROW));
                        let id = ui.scope_id().with(("key", index, n));
                        let response = ui.interact(touch, id, Sense::click_and_drag());
                        if response.clicked() {
                            *selected = Some(index);
                            *time = instant;
                        }
                        if response.drag_started() {
                            *selected = Some(index);
                            self.drag = Some((index, instant));
                        }
                        if response.dragged() {
                            if let (Some((layer, from)), Some(p)) =
                                (self.drag, response.interact_pointer_pos())
                            {
                                let to = ((p.x - left) / pps).clamp(0.0, scene.duration);
                                if move_keys(scene, layer, from, to) {
                                    self.drag = Some((layer, to));
                                    *time = to;
                                }
                            }
                        }
                        if response.drag_stopped() {
                            self.drag = None;
                        }
                        let grow = ui.ctx().animate_bool(response.id, response.hovered());
                        let r = 5.0 + 2.0 * grow;
                        ui.painter().add(egui::Shape::convex_polygon(
                            vec![
                                centre + vec2(0.0, -r),
                                centre + vec2(r, 0.0),
                                centre + vec2(0.0, r),
                                centre + vec2(-r, 0.0),
                            ],
                            accent,
                            Stroke::new(1.0, visuals.extreme_bg_color),
                        ));
                    }
                }
                let x = left + *time * pps;
                let line = visuals.text_color();
                ui.painter()
                    .vline(x, area.y_range(), Stroke::new(2.0, line));
                ui.painter().circle_filled(pos2(x, area.top()), 4.0, line);
            });
    }
}

/// Moves every keyframe of the layer at `from`, unless one is already at `to`.
fn move_keys(scene: &mut Scene, layer: usize, from: f32, to: f32) -> bool {
    let Some(layer) = scene.layers.get_mut(layer) else {
        return false;
    };
    let taken = layer.channels.iter().any(|c| {
        c.key_near(from).is_some() && c.key_near(to).is_some_and(|i| Some(i) != c.key_near(from))
    });
    if taken {
        return false;
    }
    for channel in &mut layer.channels {
        if let Some(i) = channel.key_near(from) {
            channel.keys[i].time = to;
            channel.keys.sort_by(|a, b| a.time.total_cmp(&b.time));
        }
    }
    true
}
