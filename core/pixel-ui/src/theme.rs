//! Design tokens: palette (JSON in `shared/themes`), typography and spacing.

use egui::{Color32, CornerRadius, FontFamily, FontId, Stroke, TextStyle, Theme, Visuals};
use pixel_settings::ThemeChoice;
use serde::Deserialize;

#[derive(Debug, Clone, Deserialize)]
pub struct Palette {
    pub dark: bool,
    background: String,
    panel: String,
    widget: String,
    border: String,
    text: String,
}

fn color(hex: &str) -> Color32 {
    Color32::from_hex(hex).unwrap_or(Color32::GRAY)
}

impl Palette {
    /// Falls back to the dark theme when a custom theme is missing or damaged.
    pub fn load(choice: ThemeChoice) -> Self {
        const DARK: &str = include_str!("../../../shared/themes/dark.json");
        const LIGHT: &str = include_str!("../../../shared/themes/light.json");
        let custom =
            || std::fs::read_to_string(pixel_platform::config_dir().join("theme.json")).ok();
        let json = match choice {
            ThemeChoice::Dark => DARK.to_owned(),
            ThemeChoice::Light => LIGHT.to_owned(),
            ThemeChoice::Custom => custom().unwrap_or_else(|| DARK.to_owned()),
        };
        serde_json::from_str(&json)
            .unwrap_or_else(|_| serde_json::from_str(DARK).expect("built-in theme"))
    }

    pub fn background(&self) -> Color32 {
        color(&self.background)
    }

    pub fn apply(&self, ctx: &egui::Context, accent: [u8; 3], touch: bool) {
        let accent = Color32::from_rgb(accent[0], accent[1], accent[2]);
        let mut v = if self.dark {
            Visuals::dark()
        } else {
            Visuals::light()
        };
        v.panel_fill = color(&self.panel);
        v.window_fill = color(&self.panel);
        v.extreme_bg_color = color(&self.background);
        v.override_text_color = Some(color(&self.text));
        v.widgets.noninteractive.bg_stroke = Stroke::new(1.0, color(&self.border));
        v.widgets.inactive.bg_fill = color(&self.widget);
        v.widgets.inactive.weak_bg_fill = color(&self.widget);
        v.widgets.hovered.bg_stroke = Stroke::new(1.0, accent);
        v.widgets.active.bg_fill = accent;
        v.selection.bg_fill = accent.gamma_multiply(0.55);
        v.selection.stroke = Stroke::new(1.0, accent);
        v.slider_trailing_fill = true;
        for w in [
            &mut v.widgets.inactive,
            &mut v.widgets.hovered,
            &mut v.widgets.active,
            &mut v.widgets.open,
        ] {
            w.corner_radius = CornerRadius::same(5);
        }
        let theme = if self.dark { Theme::Dark } else { Theme::Light };
        ctx.set_theme(theme);
        ctx.set_visuals_of(theme, v);
        ctx.all_styles_mut(|style| {
            style.spacing.item_spacing = egui::vec2(8.0, 6.0);
            style.animation_time = 0.08;
            if touch {
                style.spacing.interact_size.y = 40.0;
                style.spacing.button_padding = egui::vec2(12.0, 8.0);
            }
            let body = if touch { 16.0 } else { 13.5 };
            let font = |size| FontId::new(size, FontFamily::Proportional);
            style.text_styles.insert(TextStyle::Body, font(body));
            style.text_styles.insert(TextStyle::Button, font(body));
            style
                .text_styles
                .insert(TextStyle::Heading, font(body + 3.0));
            style.text_styles.insert(TextStyle::Small, font(body - 2.5));
        });
    }
}
