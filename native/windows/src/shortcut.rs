//! The history key shortcut as stored and shown on Windows ("Win+V" by default, like Super+V
//! on Linux). The keyboard hook in `keyboard.rs` matches it.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Shortcut {
    key: String,
    /// [win, ctrl, alt, shift]
    modifiers: [bool; 4],
}

const NAMES: [(&str, &str); 4] = [("Win", "Win"), ("Ctrl", "Ctrl"), ("Alt", "Alt"), ("Shift", "Shift")];

impl featherclip_desktop::Shortcut for Shortcut {
    fn saved(value: Option<&str>) -> Option<Self> {
        // Nothing saved: Win+V, as Super+V on Linux (it replaces Windows' own clipboard
        // history shortcut while FeatherClip runs). "" means the user removed it.
        let mut value = match value {
            None => return Some(Self::default_history()),
            Some("") => return None,
            Some(value) => value,
        };
        let mut modifiers = [false; 4];
        while let Some(rest) = value.strip_prefix('<') {
            let (part, tail) = rest.split_once('>')?;
            let index = NAMES.iter().position(|(name, _)| name.eq_ignore_ascii_case(part))?;
            modifiers[index] = true;
            value = tail;
        }
        // A plain Ctrl+V saved earlier is ignored: as a key shortcut it would stop Ctrl+V pasting.
        (value.chars().count() == 1 && modifiers.contains(&true))
            .then(|| Self { key: value.to_ascii_lowercase(), modifiers })
            .filter(|shortcut| !shortcut.is_paste())
    }

    fn capture(text: &str, modifiers: [bool; 4]) -> Option<Self> {
        // Slint reports [meta, control, alt, shift]; on Windows "meta" is the Windows key.
        let mut characters = text.chars();
        let character = characters.next()?;
        if characters.next().is_some() {
            return None;
        }
        // With Ctrl held a letter can arrive as its control character (Ctrl+V = U+0016).
        let character = match character as u32 {
            code @ 1..=26 => char::from(b'a' + code as u8 - 1),
            _ => character,
        };
        (character.is_ascii_graphic() && modifiers[..3].contains(&true))
            .then(|| Self { key: character.to_ascii_lowercase().to_string(), modifiers })
    }

    fn label(&self) -> String {
        // Windows order: Ctrl+Alt+Shift+Win+key.
        let mut parts: Vec<String> =
            [1, 2, 3, 0].into_iter().filter(|&index| self.modifiers[index]).map(|index| NAMES[index].1.into()).collect();
        parts.push(self.key.to_ascii_uppercase());
        parts.join("+")
    }

    fn accelerator(&self) -> String {
        let mut name = String::new();
        for (&enabled, (part, _)) in self.modifiers.iter().zip(NAMES) {
            if enabled {
                name.push_str(&format!("<{part}>"));
            }
        }
        name.push_str(&self.key);
        name
    }
}

impl Shortcut {
    /// Win+V.
    pub fn default_history() -> Self {
        Self { key: "v".into(), modifiers: [true, false, false, false] }
    }

    /// Plain Ctrl+V is paste; holding it is the separate "Hold Ctrl+V to open" switch.
    pub fn is_paste(&self) -> bool {
        self.key == "v" && self.modifiers == [false, true, false, false]
    }

    /// How the keyboard hook matches this shortcut.
    #[cfg(windows)]
    pub fn combo(&self) -> Option<crate::keyboard::Combo> {
        use crate::keyboard::{ALT, CTRL, SHIFT, WIN};
        if self.is_paste() {
            return None;
        }
        let key = crate::keyboard::virtual_key(self.key.chars().next()?)?;
        let modifiers = [WIN, CTRL, ALT, SHIFT]
            .into_iter()
            .zip(self.modifiers)
            .filter(|(_, on)| *on)
            .fold(0, |bits, (bit, _)| bits | bit);
        Some(crate::keyboard::Combo { key, modifiers })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use featherclip_desktop::Shortcut as _;

    #[test]
    fn stores_and_labels_shortcuts_in_windows_order() {
        let shortcut = Shortcut::capture("\u{16}", [false, true, true, false]).unwrap();
        assert_eq!(shortcut.label(), "Ctrl+Alt+V");
        assert_eq!(shortcut.accelerator(), "<Ctrl><Alt>v");
        assert_eq!(Shortcut::saved(Some(&shortcut.accelerator())), Some(shortcut));
        assert!(Shortcut::saved(Some("")).is_none());
        assert_eq!(Shortcut::saved(None).unwrap().label(), "Win+V");
        assert!(Shortcut::capture("v", [false, false, false, true]).is_none());
        assert_eq!(Shortcut::capture("k", [true, false, false, true]).unwrap().label(), "Shift+Win+K");
        // A saved plain Ctrl+V never becomes a key shortcut: it would stop Ctrl+V from pasting.
        assert!(Shortcut::saved(Some("<Ctrl>v")).is_none());
        assert!(Shortcut::capture("v", [false, true, false, false]).unwrap().is_paste());
    }
}
