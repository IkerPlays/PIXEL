//! Design tokens: palette (JSON in `shared/themes`), typography, shape and spacing.

use egui::epaint::Shadow;
use egui::{
    Color32, CornerRadius, FontData, FontFamily, FontId, Margin, Stroke, TextStyle, Theme, Visuals,
};
use pixel_settings::ThemeChoice;
use serde::Deserialize;
use std::sync::Arc;

pub const RADIUS: u8 = 10;
pub const CARD_RADIUS: u8 = 16;

#[derive(Debug, Clone, Deserialize)]
pub struct Palette {
    pub dark: bool,
    background: String,
    panel: String,
    widget: String,
    #[serde(default)]
    hover: Option<String>,
    border: String,
    text: String,
    #[serde(default)]
    muted: Option<String>,
}

fn color(hex: &str) -> Color32 {
    Color32::from_hex(hex).unwrap_or(Color32::GRAY)
}

/// The semibold face used for titles.
pub fn strong_family() -> FontFamily {
    FontFamily::Name("pixel-semibold".into())
}

/// Small cuts of Noto Sans CJK with the characters of each translation.
const CJK: [(&str, &[u8]); 3] = [
    (
        "zh",
        include_bytes!("../../../shared/fonts/NotoSansCJK-zh.otf"),
    ),
    (
        "ja",
        include_bytes!("../../../shared/fonts/NotoSansCJK-ja.otf"),
    ),
    (
        "ko",
        include_bytes!("../../../shared/fonts/NotoSansCJK-ko.otf"),
    ),
];

/// Installs Inter, keeping egui's fonts as fallback for symbols. The CJK fonts
/// come last, the one of `language` first so that shared characters take its shapes.
pub fn install_fonts(ctx: &egui::Context, language: &str) {
    let mut fonts = egui::FontDefinitions::default();
    fonts.font_data.insert(
        "inter".into(),
        Arc::new(FontData::from_static(include_bytes!(
            "../../../shared/fonts/Inter-Regular.otf"
        ))),
    );
    fonts.font_data.insert(
        "inter-semibold".into(),
        Arc::new(FontData::from_static(include_bytes!(
            "../../../shared/fonts/Inter-SemiBold.otf"
        ))),
    );
    let proportional = fonts.families.entry(FontFamily::Proportional).or_default();
    proportional.insert(0, "inter".into());
    let mut strong = proportional.clone();
    strong.insert(0, "inter-semibold".into());
    fonts.families.insert(strong_family(), strong);
    let mut cjk = CJK;
    cjk.sort_by_key(|(code, _)| *code != language);
    for (code, bytes) in cjk {
        let name = format!("cjk-{code}");
        fonts
            .font_data
            .insert(name.clone(), Arc::new(FontData::from_static(bytes)));
        for family in fonts.families.values_mut() {
            family.push(name.clone());
        }
    }
    ctx.set_fonts(fonts);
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

    pub fn panel(&self) -> Color32 {
        color(&self.panel)
    }

    pub fn apply(&self, ctx: &egui::Context, accent: [u8; 3], touch: bool, motion: bool) {
        let accent = Color32::from_rgb(accent[0], accent[1], accent[2]);
        let text = color(&self.text);
        let widget = color(&self.widget);
        let hover = self.hover.as_deref().map_or(widget, color);
        let mut v = if self.dark {
            Visuals::dark()
        } else {
            Visuals::light()
        };
        v.panel_fill = color(&self.panel);
        v.window_fill = color(&self.panel);
        v.extreme_bg_color = color(&self.background);
        v.faint_bg_color = widget;
        v.override_text_color = Some(text);
        v.weak_text_color = self.muted.as_deref().map(color);
        v.hyperlink_color = accent;
        v.window_stroke = Stroke::new(1.0, color(&self.border));
        v.window_corner_radius = CornerRadius::same(CARD_RADIUS);
        v.menu_corner_radius = CornerRadius::same(12);
        let shadow = Shadow {
            offset: [0, 10],
            blur: 30,
            spread: 0,
            color: Color32::from_black_alpha(if self.dark { 110 } else { 40 }),
        };
        v.window_shadow = shadow;
        v.popup_shadow = shadow;
        v.widgets.noninteractive.bg_stroke = Stroke::new(1.0, color(&self.border));
        v.widgets.inactive.bg_fill = hover;
        v.widgets.inactive.weak_bg_fill = widget;
        v.widgets.inactive.bg_stroke = Stroke::NONE;
        v.widgets.hovered.bg_fill = hover;
        v.widgets.hovered.weak_bg_fill = hover;
        v.widgets.hovered.bg_stroke = Stroke::new(1.0, accent.gamma_multiply(0.5));
        v.widgets.active.bg_fill = accent;
        v.widgets.active.weak_bg_fill = accent.gamma_multiply(0.45);
        v.widgets.active.bg_stroke = Stroke::new(1.0, accent);
        v.widgets.open.weak_bg_fill = hover;
        v.selection.bg_fill = accent.gamma_multiply(0.32);
        v.selection.stroke = Stroke::new(1.0, accent);
        v.slider_trailing_fill = true;
        for w in [
            &mut v.widgets.noninteractive,
            &mut v.widgets.inactive,
            &mut v.widgets.hovered,
            &mut v.widgets.active,
            &mut v.widgets.open,
        ] {
            w.corner_radius = CornerRadius::same(RADIUS);
            w.expansion = 0.0;
        }
        let theme = if self.dark { Theme::Dark } else { Theme::Light };
        ctx.set_theme(theme);
        ctx.set_visuals_of(theme, v);
        ctx.all_styles_mut(|style| {
            style.spacing.item_spacing = egui::vec2(8.0, 8.0);
            style.spacing.button_padding = egui::vec2(12.0, 6.0);
            style.spacing.interact_size.y = 30.0;
            style.spacing.menu_margin = Margin::same(10);
            style.spacing.window_margin = Margin::same(20);
            style.spacing.scroll = egui::style::ScrollStyle::floating();
            style.animation_time = if motion { 0.18 } else { 0.0 };
            if touch {
                style.spacing.interact_size.y = 42.0;
                style.spacing.button_padding = egui::vec2(16.0, 10.0);
            }
            let body = if touch { 16.0 } else { 13.5 };
            let font = |size| FontId::new(size, FontFamily::Proportional);
            style.text_styles.insert(TextStyle::Body, font(body));
            style.text_styles.insert(TextStyle::Button, font(body));
            style
                .text_styles
                .insert(TextStyle::Heading, FontId::new(body + 5.0, strong_family()));
            style.text_styles.insert(TextStyle::Small, font(body - 2.0));
        });
    }
}
