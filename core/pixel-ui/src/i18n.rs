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
