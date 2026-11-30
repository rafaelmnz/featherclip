//! Rows for the emoji and symbol pickers: each group's title, then its characters wrapped
//! to the number of columns that fit. The full layout is made once per (picker, width) and
//! kept, so the picker's ListView only creates the rows on screen. A "Most recent" row
//! (Settings › Search window) goes first, and a search shows only the matching characters,
//! found by their names (CLDR names and shortcodes for emoji, Unicode names for symbols).

use crate::{CharacterGroup, CharacterRow, Emoji, HistoryWindow, Symbols};
use featherclip_core::history::Store;
use slint::{ComponentHandle, Model, ModelRc, SharedString, VecModel};
use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::Rc;

/// Settings › Search window › "Show most recent first".
pub const RECENTS_PREFERENCE: &str = "character-recents";
const RECENT_EMOJI: &str = "recent-emoji";
const RECENT_SYMBOLS: &str = "recent-symbols";
/// Kept per picker; the row shows as many as fit.
const RECENT_LIMIT: usize = 64;

/// The recent characters of a picker, newest first, or none when the row is switched off.
pub fn recents(store: &Store, symbols: bool) -> Vec<SharedString> {
    if !store.preference(RECENTS_PREFERENCE, true) {
        return Vec::new();
    }
    let key = if symbols { RECENT_SYMBOLS } else { RECENT_EMOJI };
    store.value(key).unwrap_or_default().split('\n').filter(|glyph| !glyph.is_empty()).map(SharedString::from).collect()
}

/// Puts a chosen character first in its picker's recent row.
pub fn remember(store: &Store, symbols: bool, glyph: &str) {
    if glyph.is_empty() || glyph.contains('\n') {
        return;
    }
    let key = if symbols { RECENT_SYMBOLS } else { RECENT_EMOJI };
    let saved = store.value(key).unwrap_or_default();
    let list: Vec<&str> = std::iter::once(glyph)
        .chain(saved.split('\n').filter(|old| !old.is_empty() && *old != glyph))
        .take(RECENT_LIMIT)
        .collect();
    let _ = store.set_value(key, &list.join("\n"));
}

/// `recents(symbols)` gives the recent row's characters (empty when switched off), and
/// `symbol_font(glyph)` the font family to draw a symbol with ("" for the default) or `None`
/// when no font on this system has it, which leaves it out rather than showing a gap.
pub fn connect(
    ui: &HistoryWindow,
    recents: impl Fn(bool) -> Vec<SharedString> + 'static,
    symbol_font: impl Fn(&str) -> Option<SharedString>,
) {
    let emoji: Rc<Vec<CharacterGroup>> = Rc::new(ui.global::<Emoji>().get_groups().iter().collect());
    let mut fonts = HashMap::new();
    let symbols: Vec<CharacterGroup> = ui
        .global::<Symbols>()
        .get_groups()
        .iter()
        .map(|group| {
            let glyphs: Vec<SharedString> = group
                .glyphs
                .iter()
                .filter(|glyph| match symbol_font(glyph) {
                    Some(font) => {
                        fonts.insert(glyph.clone(), font);
                        true
                    }
                    None => false,
                })
                .collect();
            CharacterGroup { title: group.title, glyphs: ModelRc::from(glyphs.as_slice()) }
        })
        .collect();
    let symbols = Rc::new(symbols);
    let fonts = Rc::new(fonts);
    let names = Names::default();
    let cache: RefCell<HashMap<(bool, i32), Vec<CharacterRow>>> = RefCell::default();
    let (emoji_groups, symbol_groups, symbol_fonts) = (emoji.clone(), symbols.clone(), fonts.clone());
    let no_fonts = HashMap::new();
    ui.on_character_rows(move |symbol_picker, columns, query, _recent_version| {
        let columns = columns.clamp(1, 64) as usize;
        let (groups, fonts) = if symbol_picker { (&symbol_groups, &*symbol_fonts) } else { (&emoji_groups, &no_fonts) };
        let query = query.trim().to_lowercase();
        if !query.is_empty() {
            let found = search(groups, |glyph| names.matches(glyph, symbol_picker, &query));
            return ModelRc::from(Rc::new(VecModel::from(rows(&found, columns, fonts))));
        }
        let mut list = Vec::new();
        let recent: Vec<SharedString> = recents(symbol_picker)
            .into_iter()
            .filter(|glyph| !symbol_picker || fonts.contains_key(glyph))
            .take(columns)
            .collect();
        if !recent.is_empty() {
            list.push(title_row("Most recent".into()));
            list.push(glyph_row(&recent, fonts));
        }
        list.extend(
            cache.borrow_mut().entry((symbol_picker, columns as i32)).or_insert_with(|| rows(groups, columns, fonts)).iter().cloned(),
        );
        ModelRc::from(Rc::new(VecModel::from(list)))
    });
    ui.on_character_name(|glyph| display_name(&glyph));
    let first = Names::default();
    ui.on_first_character(move |symbol_picker, query| {
        let query = query.trim().to_lowercase();
        let groups = if symbol_picker { &symbols } else { &emoji };
        groups
            .iter()
            .flat_map(|group| group.glyphs.iter().collect::<Vec<_>>())
            .find(|glyph| !query.is_empty() && first.matches(glyph, symbol_picker, &query))
            .unwrap_or_default()
    });
}

/// The name shown when the pointer rests on a character: the CLDR name for an emoji
/// ("Face with tears of joy"), the Unicode name for a symbol ("Rightwards arrow").
pub fn display_name(glyph: &str) -> SharedString {
    let name = match emojis::get(glyph) {
        Some(emoji) => emoji.name().to_string(),
        None => glyph
            .chars()
            .filter_map(unicode_names2::name)
            .map(|name| name.to_string().to_lowercase().replace("vulgar fraction", "fraction"))
            .collect::<Vec<_>>()
            .join(" + "),
    };
    let mut characters = name.chars();
    match characters.next() {
        Some(first) => (first.to_uppercase().collect::<String>() + characters.as_str()).into(),
        None => SharedString::new(),
    }
}

fn title_row(title: SharedString) -> CharacterRow {
    CharacterRow { title, glyphs: ModelRc::default(), fonts: ModelRc::default() }
}

fn glyph_row(glyphs: &[SharedString], fonts: &HashMap<SharedString, SharedString>) -> CharacterRow {
    let row_fonts: Vec<SharedString> = glyphs.iter().map(|glyph| fonts.get(glyph).cloned().unwrap_or_default()).collect();
    CharacterRow { title: SharedString::new(), glyphs: ModelRc::from(glyphs), fonts: ModelRc::from(row_fonts.as_slice()) }
}

/// The groups with only the characters that match, empty groups left out.
fn search(groups: &[CharacterGroup], matches: impl Fn(&str) -> bool) -> Vec<CharacterGroup> {
    groups
        .iter()
        .filter_map(|group| {
            let glyphs: Vec<SharedString> = group.glyphs.iter().filter(|glyph| matches(glyph)).collect();
            (!glyphs.is_empty()).then(|| CharacterGroup { title: group.title.clone(), glyphs: ModelRc::from(glyphs.as_slice()) })
        })
        .collect()
}

/// Lower-case search names, looked up once per character.
#[derive(Default)]
struct Names(RefCell<HashMap<String, String>>);

impl Names {
    fn matches(&self, glyph: &str, symbol: bool, query: &str) -> bool {
        let mut names = self.0.borrow_mut();
        let name = names.entry(glyph.to_string()).or_insert_with(|| character_name(glyph, symbol));
        query.split_whitespace().all(|word| name.contains(word)) || glyph == query
    }
}

fn character_name(glyph: &str, symbol: bool) -> String {
    let mut name = String::new();
    if !symbol && let Some(emoji) = emojis::get(glyph) {
        name.push_str(emoji.name());
        for code in emoji.shortcodes() {
            name.push(' ');
            name.push_str(&code.replace('_', " "));
        }
    }
    for character in glyph.chars() {
        if let Some(official) = unicode_names2::name(character) {
            name.push(' ');
            name.push_str(&official.to_string());
        }
    }
    name.to_lowercase()
}

fn rows(groups: &[CharacterGroup], columns: usize, fonts: &HashMap<SharedString, SharedString>) -> Vec<CharacterRow> {
    let mut rows = Vec::new();
    for group in groups {
        rows.push(title_row(group.title.clone()));
        let glyphs: Vec<SharedString> = group.glyphs.iter().collect();
        for line in glyphs.chunks(columns) {
            rows.push(glyph_row(line, fonts));
        }
    }
    rows
}

#[cfg(test)]
mod tests {
    use super::*;

    fn group(title: &str, glyphs: &[&str]) -> CharacterGroup {
        CharacterGroup {
            title: title.into(),
            glyphs: ModelRc::from(glyphs.iter().map(|glyph| SharedString::from(*glyph)).collect::<Vec<_>>().as_slice()),
        }
    }

    #[test]
    fn wraps_each_group_to_the_columns() {
        let digits: Vec<String> = (0..7).map(|i| i.to_string()).collect();
        let digits: Vec<&str> = digits.iter().map(String::as_str).collect();
        let rows = rows(&[group("A", &digits), group("B", &digits[..3])], 3, &HashMap::new());
        let shape: Vec<(String, usize)> = rows.iter().map(|r| (r.title.to_string(), r.glyphs.row_count())).collect();
        assert_eq!(shape, [("A".into(), 0), ("".into(), 3), ("".into(), 3), ("".into(), 1), ("B".into(), 0), ("".into(), 3)]);
    }

    #[test]
    fn finds_characters_by_name() {
        let names = Names::default();
        assert!(names.matches("😂", false, "joy"));
        assert!(names.matches("😂", false, "tears joy"));
        assert!(names.matches("👍", false, "thumbs"));
        assert!(!names.matches("👍", false, "cat"));
        assert!(names.matches("½", true, "half"));
        assert!(names.matches("→", true, "right arrow"));
        assert!(names.matches("€", true, "euro"));
        let found = search(&[group("Arrows", &["←", "→"]), group("Units", &["€"])], |g| names.matches(g, true, "left"));
        assert_eq!(found.len(), 1);
        assert_eq!(found[0].glyphs.row_count(), 1);
    }

    #[test]
    fn names_shown_on_hover() {
        assert_eq!(display_name("😂"), "Face with tears of joy");
        assert_eq!(display_name("→"), "Rightwards arrow");
        assert_eq!(display_name("½"), "Fraction one half");
        assert_eq!(display_name(""), "");
    }

    #[test]
    fn recent_row_keeps_the_newest_first() {
        let directory = tempfile::tempdir().unwrap();
        let store = Store::open(&directory.path().join("history.db")).unwrap();
        remember(&store, false, "😀");
        remember(&store, false, "🎉");
        remember(&store, false, "😀");
        remember(&store, true, "→");
        assert_eq!(recents(&store, false), ["😀", "🎉"]);
        assert_eq!(recents(&store, true), ["→"]);
        store.set_preference(RECENTS_PREFERENCE, false).unwrap();
        assert!(recents(&store, false).is_empty());
    }
}
