//! The Windows font that draws each symbol of the symbol picker. Slint doesn't fall back
//! from the bundled Liberation Sans to a font that has the character, so a symbol it lacks
//! (the dot operator, many arrows and math signs) showed as an empty cell.
use std::{cell::RefCell, collections::HashMap};
use windows::{
    Win32::Graphics::Gdi::{
        CreateCompatibleDC, CreateFontW, DeleteObject, FONT_CHARSET, FONT_CLIP_PRECISION, FONT_OUTPUT_PRECISION,
        FONT_QUALITY, GGI_MARK_NONEXISTING_GLYPHS, GetGlyphIndicesW, HDC, HFONT, SelectObject,
    },
    core::PCWSTR,
};

/// Tried in this order: the UI font first, so symbols look like the rest of the text.
const FAMILIES: [&str; 4] = ["Segoe UI", "Segoe UI Symbol", "Cambria Math", "Segoe UI Historic"];

struct Fonts {
    dc: HDC,
    fonts: Vec<(&'static str, HFONT)>,
    known: HashMap<String, Option<String>>,
}

thread_local! {
    static FONTS: RefCell<Option<Fonts>> = const { RefCell::new(None) };
}

/// The family that has every character of `glyph`, or `None` to leave the symbol out.
pub fn symbol_font(glyph: &str) -> Option<String> {
    if glyph.is_empty() {
        return None;
    }
    FONTS.with(|fonts| {
        let mut fonts = fonts.borrow_mut();
        let fonts = fonts.get_or_insert_with(open);
        if let Some(known) = fonts.known.get(glyph) {
            return known.clone();
        }
        let units: Vec<u16> = glyph.encode_utf16().collect();
        let found = if glyph.chars().all(|character| (character as u32) < 0x1_0000) {
            fonts.fonts.iter().find(|(_, font)| has_all(fonts.dc, *font, &units)).map(|(family, _)| (*family).to_owned())
        } else if glyph.chars().all(|character| (0x1_D400..0x1_D800).contains(&(character as u32))) {
            // Math letters (𝔸, 𝓁…) lie outside what GDI can check; Cambria Math has them all.
            Some("Cambria Math".to_owned())
        } else {
            None
        };
        fonts.known.insert(glyph.to_owned(), found.clone());
        found
    })
}

fn open() -> Fonts {
    let dc = unsafe { CreateCompatibleDC(None) };
    let fonts = FAMILIES
        .into_iter()
        .map(|family| {
            let name = crate::win::wide(family);
            let font = unsafe {
                CreateFontW(
                    32,
                    0,
                    0,
                    0,
                    400,
                    0,
                    0,
                    0,
                    FONT_CHARSET(1),
                    FONT_OUTPUT_PRECISION(0),
                    FONT_CLIP_PRECISION(0),
                    FONT_QUALITY(0),
                    0,
                    PCWSTR(name.as_ptr()),
                )
            };
            (family, font)
        })
        .filter(|(_, font)| !font.is_invalid())
        .collect();
    Fonts { dc, fonts, known: HashMap::new() }
}

fn has_all(dc: HDC, font: HFONT, units: &[u16]) -> bool {
    let mut indices = vec![0u16; units.len()];
    unsafe {
        let previous = SelectObject(dc, font.into());
        let count = GetGlyphIndicesW(dc, PCWSTR(units.as_ptr()), units.len() as i32, indices.as_mut_ptr(), GGI_MARK_NONEXISTING_GLYPHS);
        SelectObject(dc, previous);
        count == units.len() as u32 && indices.iter().all(|&index| index != 0xFFFF)
    }
}

impl Drop for Fonts {
    fn drop(&mut self) {
        for (_, font) in &self.fonts {
            let _ = unsafe { DeleteObject((*font).into()) };
        }
    }
}
