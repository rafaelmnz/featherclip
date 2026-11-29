//! The history key shortcut as stored and shown on macOS (⌃⌥⇧⌘ + key). The event tap in
//! `keyboard.rs` matches it; holding ⌘V is the default and needs no key shortcut.
#[derive(Clone, PartialEq, Eq)]
pub struct Shortcut {
    key: String,
    /// [command, control, option, shift]
    modifiers: [bool; 4],
}

const SYMBOLS: [(&str, &str); 4] = [("Command", "⌘"), ("Control", "⌃"), ("Option", "⌥"), ("Shift", "⇧")];

impl featherclip_desktop::Shortcut for Shortcut {
    fn saved(value: Option<&str>) -> Option<Self> {
        let mut value = value.filter(|value| !value.is_empty())?;
        let mut modifiers = [false; 4];
        while let Some(rest) = value.strip_prefix('<') {
            let (part, tail) = rest.split_once('>')?;
            let index = SYMBOLS.iter().position(|(name, _)| name.eq_ignore_ascii_case(part))?;
            modifiers[index] = true;
            value = tail;
        }
        // A plain ⌘V saved earlier is ignored: as a key shortcut it would stop ⌘V pasting.
        (value.chars().count() == 1 && modifiers.contains(&true))
            .then(|| Self { key: value.to_ascii_lowercase(), modifiers })
            .filter(|shortcut| !shortcut.is_paste())
    }

    fn capture(text: &str, modifiers: [bool; 4]) -> Option<Self> {
        // Slint reports [meta, control, alt, shift]; on macOS its "control" is ⌘ and its
        // "meta" is ⌃.
        let [control, command, option, shift] = modifiers;
        let modifiers = [command, control, option, shift];
        let mut characters = text.chars();
        let character = characters.next()?;
        if characters.next().is_some() {
            return None;
        }
        // ⌥ turns keys into other characters (⌥V types √): take the key back.
        let character = if option { unoption(character).unwrap_or(character) } else { character };
        (character.is_ascii_graphic() && modifiers[..3].contains(&true))
            .then(|| Self { key: character.to_ascii_lowercase().to_string(), modifiers })
    }

    fn label(&self) -> String {
        // macOS order: ⌃⌥⇧⌘.
        let mut label: String = [1, 2, 3, 0]
            .into_iter()
            .filter(|&index| self.modifiers[index])
            .map(|index| SYMBOLS[index].1)
            .collect();
        label.push_str(&self.key.to_ascii_uppercase());
        label
    }

    fn accelerator(&self) -> String {
        let mut name = String::new();
        for (&enabled, (part, _)) in self.modifiers.iter().zip(SYMBOLS) {
            if enabled {
                name.push_str(&format!("<{part}>"));
            }
        }
        name.push_str(&self.key);
        name
    }
}

impl Shortcut {
    /// How the event tap matches this shortcut.
    pub fn combo(&self) -> Option<crate::keyboard::Combo> {
        if self.is_paste() {
            return None;
        }
        let key = crate::keyboard::key_code(self.key.chars().next()?)?;
        Some(crate::keyboard::Combo { key, flags: crate::keyboard::modifier_flags(self.modifiers) })
    }
}

impl Shortcut {
    /// Plain ⌘V is paste; holding it is the separate "Hold ⌘V to open" switch.
    pub fn is_paste(&self) -> bool {
        self.key == "v" && self.modifiers == [true, false, false, false]
    }
}

/// The key behind a character typed with ⌥ on the US layout.
fn unoption(character: char) -> Option<char> {
    const OPTION: &str = "å∫ç∂´ƒ©˙ˆ∆˚¬µ˜øπœ®ß†¨√∑≈¥Ω";
    const DIGITS: &str = "º¡™£¢∞§¶•ª";
    if let Some(index) = OPTION.chars().position(|option| option == character) {
        return Some((b'a' + index as u8) as char);
    }
    DIGITS.chars().position(|option| option == character).map(|index| (b'0' + index as u8) as char)
}

#[cfg(test)]
mod tests {
    use super::*;
    use featherclip_desktop::Shortcut as _;

    #[test]
    fn stores_and_labels_shortcuts_in_mac_order() {
        // Slint on macOS: [meta = ⌃, control = ⌘, alt = ⌥, shift]; ⌥V arrives as √.
        let shortcut = Shortcut::capture("√", [false, true, true, false]).unwrap();
        assert_eq!(shortcut.label(), "⌥⌘V");
        assert_eq!(shortcut.accelerator(), "<Command><Option>v");
        assert!(Shortcut::saved(Some(&shortcut.accelerator())) == Some(shortcut));
        assert!(Shortcut::saved(Some("")).is_none());
        assert!(Shortcut::capture("v", [false, false, false, true]).is_none());
        assert_eq!(Shortcut::capture("k", [true, false, false, false]).unwrap().label(), "⌃K");
        assert_eq!(Shortcut::capture("¡", [false, true, true, false]).unwrap().label(), "⌥⌘1");
        // A saved plain ⌘V never becomes a key shortcut: it would stop ⌘V from pasting.
        assert!(Shortcut::saved(Some("<Command>v")).is_none());
        let paste = Shortcut::capture("v", [false, true, false, false]).unwrap();
        assert!(paste.is_paste() && paste.combo().is_none());
    }
}
