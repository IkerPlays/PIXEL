//! Headless driver: runs an application's real interface without a window.

use crate::shell::{Host, PixelApp, Shell};
use egui::{Event, Modifiers, PointerButton, Pos2, RawInput, Rect};
use pixel_settings::Settings;

pub struct Harness<A: PixelApp> {
    pub host: Host<A>,
    ctx: egui::Context,
    size: egui::Vec2,
    time: f64,
    /// Keys held during the following frames.
    pub modifiers: Modifiers,
}

impl<A: PixelApp> Harness<A> {
    pub fn new(app: A, width: f32, height: f32) -> Self {
        let ctx = egui::Context::default();
        crate::theme::install_fonts(&ctx, "en");
        Self {
            host: Host::new(app, Shell::new(Settings::default(), None)),
            ctx,
            size: egui::vec2(width, height),
            time: 0.0,
            modifiers: Modifiers::NONE,
        }
    }

    /// Runs one frame with the given input events and returns the number of shapes painted.
    pub fn frame(&mut self, mut events: Vec<Event>) -> usize {
        events.insert(0, Event::ModifiersChanged(self.modifiers));
        self.time += 1.0 / 60.0;
        let input = RawInput {
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, self.size)),
            time: Some(self.time),
            events,
            ..Default::default()
        };
        let mut output = self.ctx.run_ui(input, |ui| self.host.frame(ui));
        let shapes = output.shapes.len();
        // Drive texture bookkeeping the way a renderer would.
        output.textures_delta.clear();
        shapes
    }

    /// Press at `from`, drag to `to`, release.
    pub fn drag(&mut self, from: Pos2, to: Pos2) {
        let modifiers = self.modifiers;
        let button = |pos, pressed| Event::PointerButton {
            pos,
            button: PointerButton::Primary,
            pressed,
            modifiers,
        };
        self.frame(vec![Event::PointerMoved(from)]);
        self.frame(vec![button(from, true)]);
        for i in 1..=8 {
            self.frame(vec![Event::PointerMoved(from.lerp(to, i as f32 / 8.0))]);
        }
        self.frame(vec![button(to, false)]);
    }
}
