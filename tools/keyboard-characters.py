#!/usr/bin/env python3
"""Writes android/app/src/main/assets/characters/characters.txt, the Android keyboard's emoji
and symbol panels: the same groups as the desktop pickers (native/desktop/ui/emoji.slint and
the Symbols global in featherclip.slint), each character with its name and search words in
English and Portuguese from Unicode CLDR's annotations (free under the Unicode license).

python3 -I tools/keyboard-characters.py <cldr annotations/en.xml> <cldr annotations/pt.xml>

Output: "@emoji <title>" or "@symbols <title>" starts a group; then one line per character:
glyph<TAB>name<TAB>search words, lowercase, separated by "|".
"""
import re
import sys
import unicodedata
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent


def groups(text, name):
    block = text[text.index(f"export global {name}"):]
    block = block[:block.index("];")]
    for title, glyphs in re.findall(r'\{ title: "([^"]+)", glyphs: \[([^\]]*)\] \}', block):
        yield title, re.findall(r'"((?:[^"\\]|\\.)+)"', glyphs)


def annotations(path):
    names, words = {}, {}
    for cp, kind, value in re.findall(r'<annotation cp="([^"]+)"( type="tts")?>([^<]*)</annotation>', Path(path).read_text()):
        cp = cp.replace("&quot;", '"').replace("&amp;", "&").replace("&lt;", "<").replace("&gt;", ">")
        value = value.replace("&amp;", "&").replace("&quot;", '"').replace("&lt;", "<").replace("&gt;", ">")
        if kind:
            names[cp] = value
        else:
            words[cp] = [w.strip() for w in value.split("|") if w.strip()]
    return names, words


def main():
    en_names, en_words = annotations(sys.argv[1])
    pt_names, pt_words = annotations(sys.argv[2])
    slint = (ROOT / "native/desktop/ui/emoji.slint").read_text() + (ROOT / "native/desktop/ui/featherclip.slint").read_text()
    lines = []
    for kind, global_name in (("emoji", "Emoji"), ("symbols", "Symbols")):
        for title, glyphs in groups(slint, global_name):
            lines.append(f"@{kind} {title}")
            for glyph in glyphs:
                glyph = glyph.replace('\\"', '"').replace("\\\\", "\\")
                key = glyph.replace("\ufe0f", "")
                unicode = " ".join(unicodedata.name(c, "") for c in glyph if c != "\ufe0f").lower().strip()
                name = en_names.get(glyph) or en_names.get(key) or unicode
                found = [name, unicode, pt_names.get(glyph) or pt_names.get(key, "")]
                found += en_words.get(glyph, en_words.get(key, [])) + pt_words.get(glyph, pt_words.get(key, []))
                search = "|".join(dict.fromkeys(w.lower() for w in found if w))
                lines.append(f"{glyph}\t{name}\t{search}")
    out = ROOT / "android/app/src/main/assets/characters/characters.txt"
    out.write_text("\n".join(lines) + "\n")
    print(out, len(lines))


main()
