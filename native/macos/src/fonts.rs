//! Fonts for the symbol picker. The software renderer draws each symbol with one font and
//! does not fall back per character, so each symbol gets the first macOS font that has it
//! (a sans-serif first, then the symbol and math fonts), or Core Text's own choice.
use objc2_core_foundation::{CFRange, CFRetained, CFString};
use objc2_core_text::CTFont;

const FAMILIES: [&str; 5] = ["Helvetica Neue", "Apple Symbols", "STIX Two Math", "Arial Unicode MS", "Menlo"];

thread_local! {
    static FONTS: Vec<CFRetained<CTFont>> = FAMILIES
        .iter()
        .map(|family| unsafe { CTFont::with_name(&CFString::from_str(family), 20., std::ptr::null()) })
        .filter(|font| FAMILIES.contains(&family(font).as_str()))
        .collect();
}

fn family(font: &CTFont) -> String {
    // SAFETY: a live font returns its family name.
    unsafe { font.family_name() }.to_string()
}

fn has(font: &CTFont, glyph: &str) -> bool {
    let units: Vec<u16> = glyph.encode_utf16().collect();
    let mut glyphs = vec![0u16; units.len()];
    unsafe {
        font.glyphs_for_characters(
            std::ptr::NonNull::new(units.as_ptr() as *mut u16).unwrap(),
            std::ptr::NonNull::new(glyphs.as_mut_ptr()).unwrap(),
            units.len() as isize,
        )
    }
}

/// The family to draw `glyph` with, or `None` if no visible font on this Mac has it.
pub fn symbol_font(glyph: &str) -> Option<String> {
    if glyph.is_empty() {
        return None;
    }
    FONTS.with(|fonts| {
        if let Some(font) = fonts.iter().find(|font| has(font, glyph)) {
            return Some(family(font));
        }
        let first = fonts.first()?;
        let text = CFString::from_str(glyph);
        let fallback = unsafe { first.for_string(&text, CFRange { location: 0, length: text.length() }) };
        let family = family(&fallback);
        // Hidden system fonts (".SF …") cannot be asked for by name.
        (!family.starts_with('.') && has(&fallback, glyph)).then_some(family)
    })
}

#[cfg(test)]
mod tests {
    #[test]
    fn finds_a_font_for_math_and_arrows() {
        for glyph in ["≃", "→", "⊕", "½", "€"] {
            assert!(super::symbol_font(glyph).is_some(), "{glyph}");
        }
        assert!(super::symbol_font("").is_none());
    }
}
