use crate::{history::Store, ocr_languages as ocr};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

// Settings tied to the OS, hardware, or local account stay on that device.
const TOGGLES: &[(&str, bool)] = &[
    ("auto-ocr", true),
    ("cleanup-age", false),
    ("cleanup-size", false),
];

const NUMBERS: &[(&str, i64, i64, i64)] = &[
    ("dock-height", 354, 290, 460),
    ("text-clip-limit", 8, 1, 8),
    ("image-clip-limit", 48, 1, 48),
    ("keep-images-days", 7, 1, 365),
    ("storage-limit", 2048, 64, 8192),
    ("storage-free", 20, 5, 90),
    ("file-limit-mb", 512, 1, 512),
];

#[derive(Clone, Debug, Default, Deserialize, PartialEq, Serialize)]
#[serde(transparent)]
pub struct Portable(BTreeMap<String, String>);

impl Portable {
    pub fn from_store(store: &Store) -> Self {
        let mut values = BTreeMap::new();
        for &(key, default) in TOGGLES {
            values.insert(
                key.into(),
                u8::from(store.preference(key, default)).to_string(),
            );
        }
        for &(key, default, min, max) in NUMBERS {
            values.insert(key.into(), store.number(key, default, min, max).to_string());
        }
        values.insert("theme-mode".into(), theme_mode(store).to_string());
        let ordered = ocr::configured_languages(store);
        values.insert("ocr-languages".into(), ocr::language_codes(&ordered));
        values.insert("ocr-language".into(), ordered[0].code.into());
        Self(values)
    }

    pub fn validated(&self) -> BTreeMap<String, String> {
        let mut values = self.0.clone();
        values.retain(|key, value| {
            if TOGGLES.iter().any(|&(toggle, _)| key == toggle) {
                return matches!(value.as_str(), "0" | "1");
            }
            if let Some(&(_, _, min, max)) = NUMBERS.iter().find(|number| key == number.0) {
                return value
                    .parse::<i64>()
                    .is_ok_and(|value| (min..=max).contains(&value));
            }
            match key.as_str() {
                "theme-mode" => matches!(value.as_str(), "0" | "1" | "2"),
                "ocr-languages" => ocr::parse_order(value).is_some(),
                "ocr-language" => ocr::language(value).is_some(),
                _ => false,
            }
        });
        values
    }
}

/// 0 light, 1 system, 2 dark. Older profiles stored a single "dark" toggle.
pub fn theme_mode(store: &Store) -> i64 {
    if store.preference("dark", false) {
        store.number("theme-mode", 2, 0, 2)
    } else {
        store.number("theme-mode", 1, 0, 2)
    }
}
