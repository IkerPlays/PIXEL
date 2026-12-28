//! Localization. Keys are the English text, so a missing translation is still readable.

use std::collections::HashMap;

const BUNDLES: &[(&str, &str, &str)] = &[
    (
        "en",
        "English",
        include_str!("../../../shared/localization/en.json"),
    ),
    (
        "es",
        "Español",
        include_str!("../../../shared/localization/es.json"),
    ),
    (
        "pt",
        "Português",
        include_str!("../../../shared/localization/pt.json"),
    ),
    (
        "fr",
        "Français",
        include_str!("../../../shared/localization/fr.json"),
    ),
    (
        "de",
        "Deutsch",
        include_str!("../../../shared/localization/de.json"),
    ),
    (
        "it",
        "Italiano",
        include_str!("../../../shared/localization/it.json"),
    ),
    (
        "pl",
        "Polski",
        include_str!("../../../shared/localization/pl.json"),
    ),
    (
        "tr",
        "Türkçe",
        include_str!("../../../shared/localization/tr.json"),
    ),
    (
        "ru",
        "Русский",
        include_str!("../../../shared/localization/ru.json"),
    ),
    (
        "zh",
        "简体中文",
        include_str!("../../../shared/localization/zh.json"),
    ),
    (
        "ja",
        "日本語",
        include_str!("../../../shared/localization/ja.json"),
    ),
    (
        "ko",
        "한국어",
        include_str!("../../../shared/localization/ko.json"),
    ),
];

pub fn languages() -> impl Iterator<Item = (&'static str, &'static str)> {
    BUNDLES.iter().map(|(code, name, _)| (*code, *name))
}

#[derive(Default)]
pub struct Strings(HashMap<String, String>);

impl Strings {
    pub fn load(language: &str) -> Self {
        BUNDLES
            .iter()
            .find(|(code, _, _)| *code == language)
            .and_then(|(_, _, json)| serde_json::from_str(json).ok())
            .map(Strings)
            .unwrap_or_default()
    }

    pub fn get(&self, key: &str) -> String {
        self.0.get(key).cloned().unwrap_or_else(|| key.to_owned())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_translated_character_can_be_drawn() {
        for (code, name) in languages() {
            let ctx = egui::Context::default();
            crate::theme::install_fonts(&ctx, code);
            let mut text: String = Strings::load(code).0.into_values().collect();
            text.extend(languages().map(|(_, name)| name));
            let mut missing = Vec::new();
            let mut output = ctx.run_ui(Default::default(), |ui| {
                let font = egui::FontId::proportional(14.0);
                missing = text
                    .chars()
                    .filter(|c| !c.is_control())
                    .filter(|c| !ui.fonts_mut(|f| f.has_glyph(&font, *c)))
                    .collect();
            });
            output.textures_delta.clear();
            assert!(missing.is_empty(), "{name}: {missing:?}");
        }
    }

    #[test]
    fn bundles_parse_and_share_keys() {
        let keys = |json: &str| {
            let map: HashMap<String, String> = serde_json::from_str(json).unwrap();
            let mut keys: Vec<String> = map.into_keys().collect();
            keys.sort();
            keys
        };
        let english = keys(BUNDLES[0].2);
        for (code, _, json) in BUNDLES {
            assert_eq!(keys(json), english, "{code}");
        }
        assert_eq!(Strings::load("es").get("Layers"), "Capas");
        assert_eq!(Strings::load("xx").get("Layers"), "Layers");
    }
}
