//! Small, short animations. All of them honour the "Reduce motion" setting, which sets
//! the global animation time to zero.

use egui::emath::{easing, TSTransform};
use egui::{vec2, Id, Ui};

/// 0 → 1 once, starting when `id` is first shown (or shown again after a pause).
pub fn entrance(ctx: &egui::Context, id: Id, delay: f64) -> f32 {
    let duration = ctx.global_style().animation_time as f64 * 1.8;
    if duration <= 0.0 {
        return 1.0;
    }
    let now = ctx.input(|i| i.time);
    let frame = ctx.cumulative_frame_nr();
    let start = ctx.data_mut(|d| {
        let seen: &mut (f64, u64) = d.get_temp_mut_or(id, (now, frame));
        if frame > seen.1 + 1 {
            seen.0 = now;
        }
        seen.1 = frame;
        seen.0
    });
    let t = ((now - start - delay) / duration).clamp(0.0, 1.0) as f32;
    if t < 1.0 {
        ctx.request_repaint();
    }
    easing::cubic_out(t)
}

/// Fades the content in while it slides up into place.
pub fn appear<R>(ui: &mut Ui, id: Id, delay: f64, add: impl FnOnce(&mut Ui) -> R) -> R {
    let t = entrance(ui.ctx(), id, delay);
    if t >= 1.0 {
        return add(ui);
    }
    let transform = TSTransform::from_translation(vec2(0.0, (1.0 - t) * 14.0));
    ui.with_visual_transform(transform, |ui| {
        ui.multiply_opacity(t);
        add(ui)
    })
    .inner
}
