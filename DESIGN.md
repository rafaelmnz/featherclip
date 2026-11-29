# FeatherClip design: the rules every platform follows

FeatherClip looks the same on every desktop. The macOS (and later Windows) app is **the same interface as the Linux app**, not a new design and not a "native-looking" reinterpretation. If you are about to pick colours, fonts, layouts or icons yourself, stop: they are all decided below and in the code.

## 1. Source of truth (in this order)

1. **`native/desktop/ui/featherclip.slint`**: the actual interface (both windows, every screen, every component, the `Palette` colours). On macOS this file is **compiled as is**, not rewritten (see `MACOS.md`).
2. **`docs/design/screens/*.png`**: renders of that file with sample data, light and dark. Regenerate with `./build/preview.sh docs/design/screens` (runs natively on macOS). Your app must match these pixel for pixel apart from the window frame.
3. **`docs/design/mockup-macos.png`**: the owner-approved mockup of the macOS framing (traffic lights inside the sidebar, menu bar, history dock at the bottom of the screen). Some content in it is older than the code: the **Updates** item was removed in 0.7.1 and the sidebar items changed. Where the mockup and the renders disagree on content, the renders win; the mockup only decides the macOS window framing.
4. **`assets/icon/featherclip.svg`** (app icon) and **`assets/icon/featherclip-topbar.svg`** (monochrome menu-bar mark): the owner's artwork. Never redraw, recolour or "improve" them; render sizes from them (`tools/icons/render-icons.js`).

## 2. Look and feel

Google Material 3 Expressive style, on all platforms, macOS included: soft tonal surfaces, fully rounded pills and circles, large-radius cards, four accent colours (blue, green, yellow, red) plus purple for files. **Not** macOS Aqua controls, **not** SwiftUI defaults, **not** system accent colour, **not** vibrancy or translucent sidebars.

## 3. Colours (`Palette` global)

Light / dark. Dark mode follows the system unless the user picks Light or Dark in Settings › Appearance.

| Token | Light | Dark | Used for |
|---|---|---|---|
| background | `#f8fafd` | `#131314` | Window content background |
| sidebar | `#f0f4f9` | `#1e1f20` | Main window sidebar |
| surface | `#ffffff` | `#1e1f20` | Cards |
| surface-container | `#e9eef6` | `#282a2c` | Search field, tonal buttons, switch off |
| surface-high | `#dde3ea` | `#333537` | Hover on tonal buttons |
| state-hover | `#1f1f1f0c` | `#ffffff10` | Hover overlay |
| outline / outline-subtle | `#c4c7c5` / `#e1e3e1` | `#444746` / `#333537` | Borders |
| text / muted | `#1f1f1f` / `#444746` | `#e3e3e3` / `#c4c7c5` | Text |
| primary / on-primary | `#0b57d0` / `#ffffff` | `#a8c7fa` / `#062e6f` | Icons in tonal buttons, switches, links, active card border |
| selected / on-selected | `#c2e7ff` / `#001d35` | `#004a77` / `#c2e7ff` | Selected nav item, active pill segment, primary floating button |
| g-blue, -bg, -fg | `#1a73e8`, `#d3e3fd`, `#041e49` | `#a8c7fa`, `#0842a0`, `#d3e3fd` | Text clips, device circles |
| g-green, -bg, -fg | `#1e8e3e`, `#c4eed0`, `#072711` | `#6dd58c`, `#0f5223`, `#c4eed0` | Link clips, "This device", online dot |
| g-yellow, -bg, -fg | `#e37400`, `#fef0c7`, `#3b2500` | `#fdd663`, `#593e00`, `#fef0c7` | HTML clips |
| g-red, -bg, -fg | `#d93025`, `#fce8e6`, `#410e0b` | `#f2b8b5`, `#690d07`, `#fce8e6` | Image clips, delete, Quit |
| file heading | `#f3e8fd` | `#42126b` | File clips |

Settings row icon tints (`native/desktop/src/screens.rs`): blue `#1a73e8`, purple `#8430ce`, green `#1e8e3e`, amber `#e37400`, rose `#d93025`, each on a light circle of the same hue.

## 4. Type

- One family for the whole UI, set from Rust: `screens::FONT_FAMILY` = **Liberation Sans** (SIL OFL). On macOS bundle the TTFs inside the app so the text metrics match Linux; do not switch to SF Pro.
- Colour emoji: the `Characters` component has `emoji-font: "Noto Color Emoji"`. On macOS that font is absent: expose the property up to `HistoryWindow` (an `in property` forwarded to `Characters`) and set it to "Apple Color Emoji" from Rust. That is a property addition, not a redesign; Linux keeps its default.
- Sizes used: page heading 21px bold; card and device titles 15px bold; nav and buttons 13.5px (500, selected 700; buttons 600); secondary text 13px muted; section labels 13px bold muted; small tags 11.5px bold.

## 5. Components and metrics (all in `featherclip.slint`)

| Component | Spec |
|---|---|
| IconButton | 36×36 circle (44×44 in the history top bar), 18px icon. The history brand mark uses the same 44px tonal circle with a 22px `primary` icon. Tonal variant: `surface-container` background, `primary` icon. Hover `surface-high`, pressed `selected`. |
| NavItem (sidebar) | 40px tall, radius 20, 18px icon; selected = `selected` fill with `on-selected` text and icon. |
| Sidebar | 192px wide; FeatherClip logo 28px + "FeatherClip" 16px bold; main items at the top (Devices, Pairing, OCR, Settings); About, Change log and Quit (red) at the bottom under a 1px divider. |
| Cards (settings, devices) | `surface`, 1px `outline-subtle` border, radius 22–24; device card 82px tall with a 46px tonal circle icon. |
| Switch | 48×28 pill; on = `primary` with a white knob and check mark. |
| PillButton | 36px tall, fully rounded, 13.5px semibold. |
| History tile | Square card (window height − 92px, at least 172px), radius 20, coloured header by kind (Text blue, Link green, File purple, Image red, HTML yellow) with the kind name, age, and a round 36px kind icon; the active tile has a 2.5px `primary` border. Image metadata shown as dark rounded chips (format, size, bytes). |
| Motion | 150–200 ms, easing `cubic-bezier(0.2, 0, 0, 1)`; the history window slides up from the bottom edge (`reveal`). |

## 6. Windows

- **History window ("dock"):** a borderless panel across the full width of the screen with the pointer, docked to the bottom edge, default height 354px (Settings › Appearance, 290–460). Top bar, left to right: brand mark in a 44px tonal circle, search field with filter menu, Clips / Emoji / Symbols pill switcher, + (Add photo / Add file), settings gear at the far right. Clip tiles scroll horizontally; pinned clips first, then a thin divider.
- **Main window:** 660×700 preferred, minimum 560×620. Sidebar left, content right with a 21px bold heading. On macOS the traffic lights sit inside the sidebar, top left (transparent title bar, full-size content view), exactly as in the mockup; no visible title bar strip.
- **Menu bar:** the monochrome mark from `featherclip-topbar.svg` as a template image; menu "Open FeatherClip", "Clipboard History", separator, "Quit". Clicking toggles the history window.

## 7. Never

- New colour schemes, gradients, glass or blur effects, different accent colours.
- A different layout (vertical lists instead of the horizontal tile strip, tabs instead of the sidebar, a popover instead of the dock).
- Redrawn icons. UI icons are the SVGs in `native/linux/ui/icons/` (Material Symbols, Apache 2.0, see `LICENSE` there).
- Anything that looks like CrossPaste.

## 8. How to check a UI change

Render `./build/preview.sh /tmp/fc-preview` before and after, put your app's screenshots next to `docs/design/screens/*.png` (same size, light and dark), and look for differences in colour, spacing, radius, font and icon. Report what you compared.
