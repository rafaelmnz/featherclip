# FeatherClip design: the rules every platform follows

FeatherClip looks the same on every desktop. The macOS and Windows apps are **the same
interface as the Linux app**: the same Slint file, compiled as is. They are not a new design
and not a "native-looking" reinterpretation. Android follows the same design language,
tokens and components in Jetpack Compose (section 10).

If you are about to pick a colour, font, size, radius, spacing, animation or icon yourself,
stop: every value is decided below and in the code. This document is written so the
interface can be rebuilt exactly. Every number here was read from the code (0.9.2). If the
code and this file ever disagree, **the code wins**: fix this file.

All sizes are logical pixels (`px` in Slint, `dp`/`sp` on Android). Colours are `#rrggbb`
or `#rrggbbaa`.

## 1. Source of truth (in this order)

1. **`native/desktop/ui/featherclip.slint`**: the whole desktop interface. It holds both
   windows (`FeatherClip`, the main window, and `HistoryWindow`, the search dock), the
   paste/edit dialog (`PasteDetail`), the drag ghost (`DragPreview`), the tray
   (`FeatherClipTray`), every component and the `Palette` colours. `emoji.slint` beside it
   holds only the emoji data. There is no other `.slint` file, and there must not be one.
2. **`native/desktop/src/screens.rs`**: the content of every settings page (groups, rows,
   labels, descriptions, icons, tints, defaults and limits). The UI file draws rows; this
   file decides which rows exist.
3. **`docs/design/screens/*.png`**: renders of the Slint file with sample data, light and
   dark, at the main window's default size (720×720) and a 1400×354 dock. Regenerate with
   `./build/preview.sh docs/design/screens` (headless, runs on macOS or Linux; sample data in
   `tools/ui-preview/src/main.rs`). Your result must match them apart from the window frame.
4. **`docs/design/mockup-macos.png`, `mockup-linux.png`, `mockup-windows-dark.png`**: early
   owner-approved mockups. Their *content* is older than the code (for example the Updates
   item removed in 0.7.1, and the history brand circle). They decide only the window framing
   per OS. Where a mockup and the renders disagree, the renders win.
5. **`assets/icon/featherclip.svg`** (app icon) and **`assets/icon/featherclip-topbar.svg`**
   (monochrome menu-bar/tray mark): the owner's artwork. Never redraw, recolour or
   "improve" them. Sizes are rendered from them (`tools/icons/render-icons.js`).

## 2. Look and feel

Google Material 3 Expressive, on every platform, macOS included: soft tonal surfaces,
fully rounded pills and circles, large-radius cards, four accent hues (blue, green, yellow,
red) plus purple for files, a light and a dark theme. **Not** macOS Aqua controls, **not**
SwiftUI or WinUI defaults, **not** the system accent colour, **not** vibrancy, mica or
translucent sidebars. The only translucency is the dock background (97 % opaque).

## 3. Colours (`Palette` global)

`Palette.dark` switches every token. Settings › Appearance › Theme offers Light, System and
Dark (stored as `theme-mode` 0/1/2, default System); System follows the OS through the
`system-theme-changed` callback.

| Token | Light | Dark | Used for |
|---|---|---|---|
| `background` | `#f8fafd` | `#131314` | Main window content, dock (at alpha 0.97), link-tile preview area |
| `sidebar` | `#f0f4f9` | `#1e1f20` | Main window sidebar |
| `surface` | `#ffffff` | `#1e1f20` | Cards, dialogs, menus, history tiles |
| `surface-container` | `#e9eef6` | `#282a2c` | Search field at rest, tonal buttons, switch off, segmented bars, steppers, unfocused text fields, device card hover |
| `surface-high` | `#dde3ea` | `#333537` | Hover on tonal buttons, pills and steppers; disabled pill |
| `state-hover` | `#1f1f1f0c` | `#ffffff10` | Hover overlay on nav items, settings rows, menu rows |
| `outline` | `#c4c7c5` | `#444746` | Switch-off border and thumb, radio ring, text-field border, tile hover border |
| `outline-subtle` | `#e1e3e1` | `#333537` | Card borders, dividers |
| `text` | `#1f1f1f` | `#e3e3e3` | Main text; tooltip background |
| `muted` | `#444746` | `#c4c7c5` | Secondary text, section labels, chevrons, default icon tint |
| `primary` | `#0b57d0` | `#a8c7fa` | Tonal-button icons, switch on, radio dot, focus borders, active tile border, links |
| `on-primary` | `#ffffff` | `#062e6f` | Text and icons on `primary` |
| `selected` | `#c2e7ff` | `#004a77` | Selected nav item, chosen segment, pressed buttons, default pill, Join FAB, status bar |
| `on-selected` | `#001d35` | `#c2e7ff` | Text and icons on `selected` |
| `g-blue` / `-bg` / `-fg` | `#1a73e8` / `#d3e3fd` / `#041e49` | `#a8c7fa` / `#0842a0` / `#d3e3fd` | Text clips, device and dialog circles, pairing code (first four characters), info banner |
| `g-green` / `-bg` / `-fg` | `#1e8e3e` / `#c4eed0` / `#072711` | `#6dd58c` / `#0f5223` / `#c4eed0` | Link clips, "This device" tag, online dot, "End-to-end encrypted" chip, pairing code (last four) |
| `g-yellow` / `-bg` / `-fg` | `#e37400` / `#fef0c7` / `#3b2500` | `#fdd663` / `#593e00` / `#fef0c7` | HTML clips |
| `g-red` / `-bg` / `-fg` | `#d93025` / `#fce8e6` / `#410e0b` | `#f2b8b5` / `#690d07` / `#fce8e6` | Image clips, Delete, Forget, Quit, danger pill, errors |

Colours outside `Palette`, all in the Slint file:

| Where | Light | Dark |
|---|---|---|
| File tile header / header text | `#f3e8fd` / `#681da8` | `#42126b` / `#e9d2fd` |
| File kind badge icon | `#8430ce` | `#8430ce` |
| Dialog scrim (shortcut, join, allow) | `#0000007a` | same |
| Dialog shadow | `#00000033`, blur 24, offset-y 8 | same |
| Menu shadow (dock menus) | `#0000002c`, blur 16, offset-y 4 | same |
| Tooltip shadow | `#00000028`, blur 6, offset-y 2 | same |
| Image metadata chip (`DockBadge`) | `#1f1f1fcc` with white text | same |
| Active tile shadow / rest | `#0b57d026` / `#00000014` | same |
| Search field focus glow | `#0b57d01f` | same |
| QR code card | `white` (always, so phones can scan it) | same |

**Settings row tints** (`screens.rs`; the icon circle is the tint at alpha 0.13 light,
0.22 dark, so dark mode stays readable): `BLUE #1a73e8`, `PURPLE #8430ce`,
`GREEN #1e8e3e`, `AMBER #e37400`, `ROSE #d93025`. These are fixed RGB values, the same in
both themes.

## 4. Type

- **One family for the whole UI:** Liberation Sans (SIL OFL), regular and bold, set from Rust
  with `screens::FONT_FAMILY` into each window's `font-family` (→ `default-font-family`).
  The `.deb` depends on `fonts-liberation`. macOS and Windows **embed** the two TTFs from
  `native/desktop/fonts/` (`register_fonts()` in each `main.rs`) so text metrics match Linux.
  Do not switch to SF Pro, Segoe UI or Cantarell.
- Default size: 14px in both windows (`default-font-size`).
- **Colour emoji:** `Characters.emoji-font` defaults to "Noto Color Emoji" (the `.deb`
  recommends `fonts-noto-color-emoji`), named explicitly so DejaVu Sans's monochrome emoji
  can't win the fallback. On macOS and Windows that family is absent and the font fallback
  picks Apple Color Emoji / Segoe UI Emoji. The symbol picker uses a per-glyph font list
  from `characters.rs` (`fonts`).
- Weights used: 500 (medium), 600 (semibold), 700 (bold), 800 (code characters, switch
  check). Slint renders 500/600 with the regular face and 700/800 with the bold face.

| Role | Size | Weight | Colour |
|---|---|---|---|
| Main window page heading | 24 | 700 | text |
| Dialog titles (Set shortcut, Join a device) | 22 | 700 | text |
| Pairing card title "Pair a device", PasteDetail heading 20 | 21 | 700 | text |
| Allow dialog title | 19 | 700 | text |
| Sidebar brand "FeatherClip", EmptyCard title | 16 | 700 | text |
| History tile kind name | 15.5 | 700 | header fg |
| Device card name | 15 | 700 | text |
| Text/HTML tile body | 15 | 400 | text |
| Settings row label, OCR language name, link tile title, search text | 14.5 | 600 (search 400) | text |
| Menu row (dock) | 14 | 600 | text |
| Nav item | 13.5 | 500, selected 700 | text / on-selected |
| PillButton, FAB, EmptyCard link | 13.5 | 600 (FAB 700) | see component |
| Info banner text (OCR) | 13.5 | 600 | g-blue-fg |
| Section label | 13 | 700 | muted |
| Secondary text (device platform, trailing values, notices) | 13 | 400 | muted |
| Settings row description, notices, storage table header | 12.5 | 400 (header 700) | muted |
| Segmented options (dock switcher) | 12.5 | 500, chosen 700 | muted / on-selected |
| ChoiceBar options, chip and badge text, tooltip, tile age | 12 | 500–700 | see component |
| "This device" tag | 11.5 | 700 | g-green-fg |
| Pairing code characters | 26 (shown) / 30 (join boxes) | 800 | g-blue-fg / g-green-fg |

## 5. Motion

| What | Duration | Easing |
|---|---|---|
| Standard transitions (nav, segments, switch track, radio ring, tile state, search focus, FAB) | 180 ms | `cubic-bezier(0.2, 0, 0, 1)` |
| Switch thumb, radio dot | 200 ms | `cubic-bezier(0.2, 0, 0, 1)` |
| IconButton, PillButton background | 150 ms | `cubic-bezier(0.2, 0, 0, 1)` |
| Hover fills (rows 140 ms, stepper 140 ms, text field 160 ms, device card 160 ms, nav text colour 160 ms, menu rows 120 ms, QR refresh 120 ms, EmptyCard link 150 ms, filter button 150 ms) | as listed | `ease-out` |
| QR fade when the code expires (opacity 1 → 0.12) | 200 ms | `ease-out` |
| **Dock slide** (open and close) | 190 ms | open: ease-out cubic `1 − (1 − t)³`; close: ease-in cubic `t³` |

The dock slides up from the bottom edge of the screen and back down. A partial slide (a
turnaround mid-way) on macOS and Windows takes `190 ms × distance`, at least 60 ms. The
OS layer drives the slide in one of two ways, which must look identical:

- **`HistoryWindow.reveal`** (0 → 1): the dock's background panel is drawn at
  `y = (1 − reveal) × height`. Used for the first frame and as a fallback.
- **Moving the window**: macOS and Windows move the window each frame. On GNOME, X11 window
  moves are choppy at 120 Hz, so the Linux app asks the FeatherClip GNOME Shell extension to
  animate the window actor itself (`SlideDock(open, duration)`, extension version 12): the
  actor's `translation_y` eases between the window height and 0 under a clip, at the
  display's refresh rate. With an older or missing extension it falls back to moving the
  window.

## 6. Components (all in `featherclip.slint`)

### Icon
`Image` with `colorize: tint` (default `muted`) and `image-fit: contain`. `name` maps to an
SVG in `native/desktop/ui/icons/` (Material Symbols, Apache 2.0, `LICENSE` there). Names:
devices, linux, phone, laptop, windows, key, settings, keyboard, share, info, changelog,
update, quit, close, back, next, up, down, add, search, offline, palette, rocket, clipboard,
sync, storage, text, link, html, image, shield, feather, font, emoji, symbols, pin, edit,
brand, notifications, extension, folder (also "file"), terminal, copy, cut, delete, star,
filter. Unknown names show `info`. `brand.svg` is the monochrome FeatherClip mark.

### IconButton
36×36 circle (callers set 42 or 44 in the dock top bar), 18px icon centred, `tint` default
`text`. Background: pressed `selected`, hover `surface-high`, else `surface-container` if
`tonal`, otherwise transparent. Disabled: opacity 0.36. Pointer cursor. 150 ms.

### NavItem (sidebar)
40px tall, radius 20. Row: padding left 16, right 14, spacing 12, 18px icon, label 13.5px
(500; 700 when selected), elided. Selected: `selected` fill, `on-selected` icon and text.
Hover: `state-hover`. `tint` (default `muted`) colours the icon; a non-default tint also
colours the text (Quit uses `g-red`). 180 ms; text colour 160 ms ease-out.

### SwitchDot (toggle)
48×28 pill, radius 14. **Off:** `surface-container` track with a 2px `outline` border;
14px `outline` thumb at x 6, y 7. **On:** `primary` track, no border; 20px `on-primary`
thumb at x 24, y 4 with a "✓" (12px, weight 800, `primary`). Track 180 ms, thumb position,
size and colour 200 ms, both `cubic-bezier(0.2, 0, 0, 1)`.

### RadioDot (one choice of a list)
22px ring, radius 11, 2px border: `primary` when chosen, else `outline` (180 ms). Inner
`primary` dot grows from 0 to 10px when chosen (200 ms). Used as the trailing control of
`RowAction.radio` rows. The whole row is the tap target.

### PillButton
36px tall (callers use 40 or 44 in dialogs), radius = height / 2, min-width = label + 32.
Label 13.5px, 600, centred. Variants:

| Variant | Background | Text |
|---|---|---|
| default | `selected`; hover `surface-high` | `on-selected` |
| `primary` | `primary`; pressed `primary.darker(0.1)` | `on-primary` |
| `flat` | transparent; hover `surface-high` | `on-selected` |
| `danger` | `g-red` | `#ffffff`; dark: `g-red-bg` (7:1 on the light red) |
| disabled | `surface-high` | `muted` |

### StepperButton
32px circle, `surface-container`; hover `surface-high`, pressed `selected`; disabled:
transparent at opacity 0.36. Symbol "−" or "+", 16px, 700, `primary`. 140 ms ease-out.

### DialogField (text field)
48px tall, radius 14, text inset 16 left and right, 14px text, placeholder `muted`.
Unfocused: `surface-container` with a 1px `outline` border. Focused: `surface` with a 2px
`primary` border. 160 ms ease-out.

### ChoiceBar (segmented choice)
36px tall, min width 144, preferred 186, radius 18, `surface-container`, 1px
`outline-subtle` border, padding 3, spacing 2. Segments share the width, radius 15; the
chosen one is `selected` with `on-selected` 12px 700 text, the others transparent with
`muted` 12px 500. 180 ms.

### SettingsCard (the settings page pattern)
Every settings page is a list of groups: a section label (indented 4px) and a
`SettingsCard`, with 8px between label and card and 4px extra after each card. The page
scrolls (`ScrollView`, padding 22 left/right, 20 bottom, spacing 10).

- **Card:** `surface`, radius 22, 1px `outline-subtle` border, clipped.
- **Row minimum height:** the larger of its content's preferred height and a base: 124px for a
  choice row with more than three options, 56px for a radio row, 60px without a description,
  72px with one. So long descriptions (Security, Libraries) make the row taller.
- **Row layout:** padding 18 left/right, 10 top/bottom, spacing 14, vertically centred:
  1. Icon circle (only if `icon` is set): 40px, the row tint at alpha 0.13 light / 0.22
     dark, with a 19px icon in the tint.
  2. Text column (stretches, spacing 3): label 14.5px 600 `text`, elided; description 12.5px
     `muted`, word-wrapped. The description sits in a box whose height is the text's
     wrapped height at the column's width. That is how wrapped text gets its height in a
     Slint layout. Binding the text's width directly causes a binding loop.
  3. Trailing control by `RowAction`:

| `RowAction` | Trailing | Tap |
|---|---|---|
| `none` | `trailing` text if set (13px `muted`, right-aligned) | none |
| `open` | `trailing` text + 16px `next` chevron (`muted`) | opens `target` screen |
| `command` | 16px chevron | runs `key` |
| `toggle` | `SwitchDot` | flips it |
| `radio` | `RadioDot` | picks it |
| `number` | `−` stepper, value (64px wide, 13px 600, centred, e.g. "512 MB"), `+` stepper, spacing 4 | steppers only |
| `slider` | std `Slider` 108px wide + value label 42px (12px 600 `muted`), spacing 8; applied on release | slider only |
| `choice` | `ChoiceBar` when ≤ 3 options; with more, the bar moves to its own line under the label (padding left 72 with an icon, 18 without; right 18; bottom 12) | segments only |

- **Hover:** `state-hover` on tappable rows (open, toggle, command, radio), 140 ms ease-out,
  pointer cursor.
- **Dividers:** 1px `outline-subtle` between rows, inset 18px from both sides.
- **Accessibility:** each row is a button with its label; toggle and radio rows are
  checkable.

### Sidebar (main window)
192px wide, `sidebar` background. Column: padding left 12, right 12, top 20, bottom 14,
spacing 4.
1. Brand row, 44px tall, padding-left 8, spacing 10: a 32px `g-blue-bg` circle with the
   20px `brand` icon in `g-blue` (at 6,6), then "FeatherClip" 16px 700.
2. 8px spacer.
3. NavItems: **Devices** (`devices`, selected for Devices and Device details),
   **Pairing** (`key`), **OCR** (`text`), **Settings** (`settings`, selected on every
   settings sub-page).
4. Stretch.
5. 1px `outline-subtle` divider, 6px spacer.
6. **About** (`info`, also selected on Security and Libraries), **Change log**
   (`changelog`), **Quit** (`quit`, tint `g-red`).

### SectionLabel
Text 13px 700 `muted`, 28px tall, vertically centred.

### DeviceCard
82px tall, radius 22, 1px border. Rest: `surface` with `outline-subtle`. Hover (only when
interactive, i.e. this device): `surface-container` with border `primary` at alpha 0.45,
160 ms. Row: padding 18 left/right, spacing 14: a 46px `g-blue-bg` circle with a 22px
`g-blue` icon (linux, laptop, phone, windows…); then a column (spacing 4): the name 15px 700
plus, for this device, a "This device" tag (22px tall, label + 16 wide, radius 11,
`g-green-bg`, 11.5px 700 `g-green-fg`); and a second line with an 8px presence dot
(online: filled `g-green`; offline: 1.5px `muted` ring) and the platform/status text, 13px
`muted`.

### EmptyCard
Radius 24, `surface`, 1px `outline-subtle`, padding 24, spacing 12, centred: a 58px
`surface-container` circle with a 28px `primary` icon, title 16px 700, description 13.5px
`muted`, optional divider and 36px link button (radius 18, hover `selected`, 13.5px 600
`primary`).

### DockMenuRow (dock menus)
Radius 12. 17px icon at x 10 (tint default `primary`), label at x 38, 14px 600. Hover
`state-hover`; selected `selected` with a 1px `primary`-at-0.45 border. 120 ms ease-out.

### DockBadge (image metadata chip)
24px tall, label + 16 wide, radius 12, `#1f1f1fcc`, white 12px 600 text.

### Tooltip (dock top bar)
26px tall, label + 18 wide, radius 13, background `text`, label `surface` 12px 600, shadow
`#00000028` blur 6 offset-y 2. Shown under Add and Settings (y 58), clamped 8px from the
window edges. The character picker uses the same tooltip for a glyph's name after a 400 ms
hover, above the glyph (below it in the top row).

## 7. Main window (`FeatherClip`)

- Title "FeatherClip", icon `icons/featherclip.png`.
- **Preferred 720×720, minimum 680×660** (small enough for a laptop, large enough that every
  screen, the pairing code included, shows in full with Windows' wider font rendering).
- Layout: `Sidebar` (192px) | content. Content column:
  - **Header:** 68px tall, padding left 22, right 18, spacing 10. On sub-pages a tonal
    `IconButton` with `back` comes first. Then the heading, 24px 700, elided. Headings come
    from `screens::title()` (e.g. "Device details", "Notification sound", "Change log").
  - **Body:** the screen's content, usually padding 22 left/right and 20 bottom.
  - **Status bar** (only when `status` is set): 40px, `selected` fill, text at x 18, 13px
    600 `on-selected`, elided.
- Sub-page parents (`screens::parent`): Device and Join → Devices; Appearance, Storage,
  Files, Shortcuts, Sync port, Notification sound → Settings; Storage directory → Storage;
  Security and Libraries → About.

### Screens

**Devices.** Padding 22/22/20, spacing 10. "My devices" label (26px box, inset 4), this
device's `DeviceCard` (tap → Device details). A scroll area: "Paired devices" label, then
one row per peer: its `DeviceCard` (not interactive, with presence) and a tonal red
`delete` IconButton ("Forget <name>", opens the Forget dialog), spacing 8. Without peers: an `EmptyCard`, 210px tall,
icon `devices`, "No paired devices yet" / "Open Pairing here and scan the QR code with your
phone, or use Join a device on a computer." At the bottom right, the **Join a device**
extended FAB: 212×48, radius 16, `selected` (hover `g-blue-bg`, pressed `primary`), shadow
`#0000001e` blur 6 (hover 12) offset-y 3, an 18px `add` icon and "Join a device" 13.5px 700
in `on-selected` (`on-primary` when pressed), padding 18, spacing 10.

**Device details.** "Device name" label, a `DialogField` and a primary "Save" pill (44px,
enabled only when changed), then a "This device" card: Platform, IP addresses, Connection
port (info rows, `BLUE`).

**Pairing.** A scrolling card: radius 26, `surface`, 1px `outline-subtle`, padding 24,
spacing 12, centred:
1. 48px `g-blue-bg` circle with a 22px `key` icon.
2. "Pair a device", 21px 700.
3. "On the other device, choose Join a device and type this code. A phone can scan the QR
   code instead." 13px `muted`, centred.
4. QR card: 248×248, radius 22, white, 1px `outline-subtle`, QR image 220×220 at 14,14. When
   the code expires the QR fades to 0.12 and a 72px refresh button appears in the middle
   (`g-blue`, hover `g-blue-fg`, shadow `#00000033` blur 12 offset-y 3, 30px white `sync`
   icon) that shows a new code.
5. The code, 8 characters in boxes: 38×52, radius 12, spacing 6, a "–" (26px `muted`) after
   the fourth. First four `g-blue-bg` with `g-blue-fg` text, last four `g-green-bg` with
   `g-green-fg` text, 26px 800. Opacity 0.4 when expired.
6. "Valid for N more seconds." (counts down each second) or "This code expired. Press the
   button on the QR code for a new one." 12.5px `muted`.
7. "End-to-end encrypted" chip: 26px tall, label + 38 wide, radius 13, `g-green-bg`, a 14px
   `shield` icon in `g-green` at 10,6, text 12px 700 `g-green-fg` at x 28.
8. Optional notice with a primary "Show a new code" pill.

**Join a device** (dialog over Devices; the header still says "Devices"). Scrim
`#0000007a`. Card: width min(500, window − 32), height = content, radius 28, `surface`,
1px `outline-subtle`, dialog shadow. Padding 32 left/right, 28 top, 24 bottom. Content:
48px `g-blue-bg` circle with 22px `key`; 14px gap; "Join a device" 22px 700; 6px; "On the
other device, open Pairing and type the code it shows." 13.5px `muted`; 24px; eight code
boxes 44×62, radius 14, spacing 7, "–" (28px) after the fourth; filled boxes `g-blue-bg`,
empty `surface-container`; the box being typed into has a 2px `primary` border, the others
1px `outline-subtle`; characters 30px 800 `g-blue-fg`. A hidden 1px `TextInput` takes
typing and pasting. 12px; hint "Letters and numbers. Paste works too." (or the device
notice) 12.5px `muted`, max 36px; 22px; two equal 44px pills, "Cancel" and primary "Join"
("Joining…" while pairing; enabled with 8 characters). Escape cancels.

**Allow dialog** (when another device typed this device's code). Scrim `#0000007a`, card
min(400, window − 32) × 212, radius 28, padding 24, spacing 12: a 40px `g-blue-bg` circle with
20px `devices`, "Allow <name> to connect?" 19px 700; "It typed this device's code. Once
allowed, the two devices share their clipboard history." 13px `muted`; flat "Don't allow"
and primary "Allow" (min 106) pills, 40px. Escape denies, Return allows.

**Forget dialog** (the bin of a paired device; `QuestionCard` in the Slint file). Same card as the Allow dialog (it grows with a
long name), with a 40px `g-red-bg` circle and 20px `delete` in `g-red`: "Forget <name>?" 19px
700; "The two devices stop syncing, and have to be paired again to reconnect. Clips already in
your history stay." 13px `muted`; default "Cancel" and danger "Forget" (min 106) pills, 40px.
Escape, Return and a click outside cancel.

**Set shortcut dialog.** Scrim `#0000007a`, card min(404, window − 28) × 338 (370 with an
error), radius 28, padding 24, spacing 16: a 40px `g-blue-bg` circle with 20px `keyboard` and
"Set shortcut" 22px 700; instructions 14px `muted` (min 68px tall); a capture box 48px,
radius 14, 2px `primary` border on `surface-container`, 18px `edit` icon at 14,15, the
combination right-aligned 13.5px 600 ("Waiting for key press…" in `muted`); optional error
12.5px 600 `g-red`; flat "Cancel" and primary "Confirm" (108 wide) pills, 40px.

**OCR.** Padding 22/22/20, spacing 12. An info banner: 64px, radius 18, `g-blue-bg`, padding
16, 22px `info` icon in `g-blue`, text 13.5px 600 `g-blue-fg`. An "Automatic OCR" toggle
card. "Recognition order" card (radius 22): rows 58px, padding 18/16, spacing 6: the order
number (20px wide, 13px 700 `muted`), the language name (14.5px 600), "Download" pill if
missing, `up` / `down` IconButtons (`primary`) and a `close` IconButton (`g-red`, disabled
for the last language). "Other language packs" card: rows 58px with an "Enable" or
"Download" pill. Dividers inset 18.

**Storage.** "Storage statistics" label with an All / Pinned `ChoiceBar`; a stats card
(radius 22, padding 18, spacing 8): header Type / Count (66 wide) / Size (104 wide) 12.5px
700 `muted`; rows 36px with a 30px tinted circle (alpha 0.13/0.22) and a 16px icon, label
600, count and size in `muted`; a divider; "Clear all unpinned items" with a "Clear now"
pill, which becomes "Permanently delete all unpinned clips?" with flat "Cancel" and danger
"Delete unpinned". Then the settings groups from `screens.rs` (section 8).

**Storage directory / Sync port.** An explanation (`muted`), a `DialogField` ("Storage
directory" or "Sync port", placeholder "24940") and a primary 40px pill ("Use after
restart", "Save port").

**Change log.** One block per release: a section label with the version and a card (radius
20, padding 18, spacing 8) of "•  " lines. Parsed at build time from
`native/linux/CHANGELOG.md` (`screens::releases`), so the heading must be the version
before the release build.

## 8. Settings content (`screens.rs`)

Group titles, then rows as *label* (action, icon, tint), default or range.

- **Settings**
  - General: *Appearance* (open, palette, PURPLE) "Theme and search window"; *Shortcuts*
    (open, keyboard, BLUE, trailing = current shortcut); *Launch at startup* (toggle,
    rocket, ROSE); automatic-paste switch where the OS needs one (toggle, keyboard, BLUE,
    label from the platform).
  - Clipboard: *Storage* (open, storage, AMBER); *Files* (open, folder, BLUE).
  - Passwords and other private text: *Sync private text* (toggle, shield, GREEN, off);
    *Keep private text for* (choice, shield, PURPLE: 1 min / 5 min / 1 hour / 1 day /
    Always, so on its own line).
  - Sync: *Sound when a clip arrives* (toggle, notifications, GREEN, on, "Not while Do Not
    Disturb is on"); *Notification sound* (open, notifications, GREEN, trailing = sound
    name); *Sync over the internet* (toggle, link, BLUE, on); *Port* (open, devices,
    PURPLE, trailing = port, default 24940).
- **Appearance:** *Theme* (choice Light / System / Dark); "Search window": *Window height*
  (slider 290–460 px, default 354), *Scroll sensitivity* (slider 60–180 %, step 5, default
  115), *Show most recent emoji and symbols* (toggle, emoji, on).
- **Notification sound:** one group, "Tap a sound to hear it", seven `radio` rows without
  icons (so the text starts at the card's 18px inset): Low duet (default), Pop, Wood tap,
  Bubble, Felt bell, Whisper tick, Classic chime, each with a one-line description
  (`core/src/sound.rs` `SOUNDS`). A tap selects the sound and plays it.
- **Storage:** Storage directory (open); Size limits: *Text clip limit* 1–8 MiB (8),
  *Image clip limit* 1–48 MiB (48); Automatic cleanup: *Remove cleaned-up clips on other
  devices* (off), *Clean up by age* (off), *Keep images for* 1 day / 1 week / 1 month,
  *Clean up by storage size* (off), *Storage limit* 64–8192 MiB step 64 (2048), *Amount to
  free each time* 5–90 % step 5 (20).
- **Files:** Save folder (command, choose folder); Limits: *Largest file* 1–512 MB step 16
  (512), an info row about adding files; Synced files: count and size, *Remove synced
  files* (command, delete, ROSE).
- **Shortcuts:** "Window": platform rows, then *Show or hide search window* (command, opens
  the Set shortcut dialog).
- **About:** "What is FeatherClip?" (feather); Version, License "GNU AGPL v3", Updates; then
  *Security* (open, shield, GREEN) and *Libraries* (open, extension, PURPLE).
- **Security:** groups from `core::about::SECURITY`, info rows with `shield` in GREEN.
- **Libraries:** *Check for updates* (command, update, PURPLE), then one group per
  component set with name, detail and status (trailing).

## 9. History window (`HistoryWindow`, "the dock")

- Window title "FeatherClip Search" (the GNOME extension finds the window by this title),
  frameless, always on top, transparent background, default font 14px, preferred 920×354.
  The OS layer makes it as wide as the screen under the pointer and docks it to the bottom
  edge. Height: Settings › Appearance › Window height (290–460, default 354).
- **Background panel:** the window's width × (height + 32) so its bottom border sits below the
  screen edge; top corners radius 28; 1px `outline-subtle` border; `background` at alpha
  0.97; clipped; positioned at `y = (1 − reveal) × height`.
- **Top bar** (y 13–57):
  - Brand mark at x 22, y 13 in a 44×44 box: the 22px `brand` icon in `primary`, **without**
    a circle behind it (owner's choice).
  - Centre group, width `min(window − 2 × (22 + 44 + 18), 940)`, centred:
    - Search field: x = group start, y 14, width `max(160, group − 248 − 42 − 24)`, 42px tall,
      radius 21. At rest `surface-container` with a 1px `outline-subtle` border. While
      typing in it, `surface` with a 1.5px `primary` border and a glow (`#0b57d01f`, blur
      12, offset-y 2), 180 ms.
      - Inside at 4,4: the type-filter button, 54×34, radius 17, `selected` when open or
        filtering. It holds an 18px icon (`search`, or the active filter's icon in its
        tint) and a drawn 9×5 chevron (stroke 1.6, round caps; drawn because Liberation Sans
        on Windows has no "▾").
      - Text and placeholder at x 64, 14.5px: "Search clipboard", "Search emoji…" or
        "Search symbols…". Text cursor 1.5px only while typing.
    - Segmented switcher: 12px after the field, 248×42, radius 21, `surface-container`, 1px
      `outline-subtle`, padding 4, spacing 2. Three equal segments, radius 17: "Clips",
      "Emoji", "Symbols", 12.5px; the chosen one is `selected` with a "✓ " prefix, 700,
      `on-selected`; others 500 `muted`. 180 ms.
    - Add: 12px after the switcher, a 42px tonal IconButton with a `primary` `add` icon
      ("Add a picture or file").
  - Settings: a 44px tonal IconButton at the right edge (x = window − 22 − 44, y 13), `primary`
    `settings` icon. It opens the main window.
- **Filter menu:** 150×232 at the search field (y 62), radius 18, `surface`, 1px
  `outline-subtle`, menu shadow, padding 6, spacing 2. DockMenuRows: All types (`filter`,
  `muted`), Text (`text`, g-blue), Link (`link`, g-green), HTML (`html`, g-yellow), Image
  (`image`, g-red), Files (`file`, primary).
- **Clip menu** (right click on a tile): 164 wide (196 when deleting several), 192 tall (226
  for images), same style. Rows: Copy, Cut, Edit (images: Open image), Copy text (images
  only, OCR), Pin / Unpin, Delete or "Delete selected (N)" (`delete`, `g-red`). Rows are
  clamped 6px inside the window.
- **Pinned clip question:** deleting (menu or Delete key) or cutting a pinned clip, or
  deleting marked clips with a pinned one among them, asks first: `#0000007a` over the whole
  panel and the same card as the Forget dialog (`QuestionCard`), with a `delete` (or `cut`)
  icon, "Delete pinned clip?", "Delete 3 clips?" or "Cut pinned clip?", what happens to it,
  and "Cancel" and danger "Delete" / "Cut". Return confirms, Escape or a click outside
  cancels, and a held key never answers it, nor does a key pressed at it do anything more until it is let go. Nothing scrolls or pastes behind it.
  Unpinned clips are deleted right away.
- **Tiles strip** (y 66 to window − 12, clipped, scrolls horizontally): tiles are square,
  `card-size = max(172, window height − 92)`, 14px apart, starting at x 18. Pinned clips
  come first. When there are pinned and unpinned clips, a 14px extra gap holds a divider:
  2px wide, radius 1, `primary` at alpha 0.35, from y 16 to strip height − 12. Only the
  visible tiles (+2) exist. The strip moves freely, not tile by tile: at 100 % sensitivity
  72px of touchpad travel (either axis) passes one tile, a wheel notch two (up to four when
  spun fast), gliding 120ms `ease-out`. The selection moves only to stay on screen, and to
  the first or last tile at either end; when all tiles fit, scrolling moves it (one tile a notch). Empty: "No matching clipboard items" (600, `muted`, centred).
- **Emoji / Symbols panel:** replaces the strip (x 18, y 68, width − 36, to 14px from the
  bottom). `Characters`: radius 20, `surface`, 1px `outline-subtle`. Rows are 34px for a
  group title (13px 600 `muted`, at y 12) or 43px for glyphs. Glyph cells are 40×40, radius
  12, hover `selected`, on a 43px grid, glyph 23px. Columns = `floor(grid / 43)` where the
  grid is the panel width − 28 (a third of the width, centred, on screens wider than
  3000px). Typing filters by name, Return inserts the first match.

### HistoryTile
- Radius 20, `surface`, clipped. Rest: 1px `outline-subtle` border, y 6, shadow `#00000014`
  blur 2 offset-y 1. Hover: `outline` border, y 3, blur 8. Active (selected or marked): 2.5px
  `primary` border, y 2, shadow `#0b57d026` blur 12 offset-y 3. Animated 180 ms
  `cubic-bezier(0.2, 0, 0, 1)` (y, border colour and width, shadow blur).
- **Header**, 52px tall, tonal by kind:

  | Kind | Name | Header bg / fg | Badge icon |
  |---|---|---|---|
  | text | Text | g-blue-bg / g-blue-fg | g-blue |
  | link | Link | g-green-bg / g-green-fg | g-green |
  | html | HTML | g-yellow-bg / g-yellow-fg | g-yellow |
  | image | Image | g-red-bg / g-red-fg | g-red |
  | file | File | `#f3e8fd` / `#681da8` (dark `#42126b` / `#e9d2fd`) | `#8430ce` |

  Kind name at 16,8 (15.5px 700); age at 16,27 (12px 500, fg at alpha 0.75). Kind badge: a
  34px circle at y 9, 48px from the right edge (74 when pinned), `surface` at alpha 0.78
  (0.36 dark), with a 19px kind icon. While Ctrl (⌘ on macOS) is held, the tiles entirely
  on screen (nine at most) show a number there instead, counted from the first of them, also
  while the strip moves; in a window too narrow for a whole tile, the one that shows most is 1.
  `primary` circle, `on-primary` digit 15.5px 700, no animation. Pinned: a 24px `primary` circle 34px from the right at
  y 14 with a 13px `on-primary` `pin`.
- **Body** (from y 52):
  - Text / HTML / File: the text at 14,12 (15px, word-wrap, elided), metadata at the bottom
    (x 14, 28px from the bottom, 12.5px 500 `muted`; e.g. "56 characters", "PDF · 4.2 MB").
  - Image: a checkerboard (`icons/checkerboard.png`) under the image (`contain`), and a
    centred row of DockBadges 34px from the bottom: "PNG", dimensions, size (spacing 4).
  - Link: a preview area (`background`, height = body − 54) with the page image (`cover`)
    when previews are on and there is one. Otherwise an inner `surface` box (inset 12,
    radius 14) with the page description (13.5px) or a 30px `link` icon and the title. Below:
    the title (14.5px 700) at 50px from the bottom and the URL (12.5px `muted`) at 27px.
- **Input:** click selects (Ctrl/Shift for several); double-click or Return pastes; Ctrl (⌘) +
  1–9 pastes the tile with that number when the number is let go, also from the search
  field, and a number no tile shows does nothing; drag
  after 8px of movement or a 220 ms hold starts a drag-and-drop; right click opens the clip
  menu.

### DragPreview
A frameless transparent window showing a snapshot of the tile at opacity 0.76, with a crisp
2.5px `primary` border, radius 20, drawn on top for the whole drag.

### PasteDetail (Edit / Open image)
500×380 window, `background`, padding 20, spacing 14: heading 20px 700; a box (radius 18,
`surface`, 1px `outline-subtle`) with the image (`contain`) or a scrolling editable text
(14px, inset 14); flat "Close" and primary "Save" (when editable) pills, 40px.

### Tray / menu bar (`FeatherClipTray`)
Icon `icons/featherclip-tray.svg`, tooltip "FeatherClip". Click toggles the dock. Menu:
"Open FeatherClip", "Clipboard History", separator, "Quit". On macOS the menu-bar item uses
the monochrome `featherclip-topbar.svg` as a template image. On GNOME the extension adds
its own top-bar icon.

## 10. Per-OS framing (the only allowed differences)

- **Linux (GNOME):** both windows are X11 windows through XWayland (FeatherClip needs XFixes
  to watch the clipboard). Normal window frame for the main window. The dock is placed and
  animated as in sections 5 and 9.
- **macOS:** transparent title bar, full-size content view, hidden title, so the traffic
  lights sit on the sidebar, top left (`MACOS.md`, `mockup-macos.png`). Menu bar item
  instead of a tray. The dock is a borderless panel at the bottom of the screen with the
  pointer.
- **Windows:** normal window frame for the main window; tray icon in the notification area
  (`docs/screenshots/windows-tray.png`); the dock as on the other systems
  (`windows-history.png`).

A platform difference that has to show in the UI goes through an `in property` on the
window, with the Linux behaviour as the default. Never fork the Slint file.

## 11. Android (Compose, `android/app/src/main/java/app/featherclip/ui/`)

Same tokens and component specs, rebuilt in Compose. Font: the system default
(`FontFamily.Default`), not Liberation Sans.

- **Tokens** (`Theme.kt`, `Fc`): the same values as `Palette`, short names (`bg`, `sc` =
  surface-container, `sh` = surface-high, `os` = outline-subtle, `sel` / `onSel`), plus
  `purple` / `purpleBg` / `purpleFg` (light `#8430ce` / `#f3e8fd` / `#2c0a4f`, dark
  `#d7aefb` / `#5b2187` / `#f3e8fd`) and `scrim` (light `#00000052`, dark `#00000080`).
  `Fc.tint(name)` maps blue/text, green/link, yellow/html, red/image, purple/file to
  accent, container and on-container colours. The Material 3 colour scheme is filled from
  these tokens.
- **Components** (`Components.kt`): `IconBtn` 40dp circle; `Section` 13sp bold `muted`, 28dp;
  `TopBar` 64dp, title 22sp medium; `Pill` 40dp, radius height / 2, padding 20, 14sp
  semibold, optional 16dp icon; `Chip` 32dp, radius 16, 16dp icon, 13sp semibold
  (selected `sel`); `FcSwitch` 48×28 with the same thumb positions as the desktop
  (off 14dp at 7,7; on 20dp at 24,4 with a check); `ChoiceBar` 186×36 (padding 3, 12sp; a
  taller variant uses padding 5 and 15sp); `Stepper` 32dp circles with a 64dp value;
  `SettingsCard` radius 22, rows 60dp / 72dp with a description, 40dp icon circle at alpha
  0.13, 19dp icon, label 14.5sp semibold, description 12.5sp (2 lines max), trailing 13sp,
  dividers inset 18; `DeviceCard` 82dp, radius 22, 46dp circle, 22dp icon, 15sp bold name,
  "This device" tag 22dp; `InfoBox` radius 18 on `sidebar`.
- **Layout** (`Main.kt`): narrow screens (< 600dp wide) show the history with a modal
  navigation drawer (300dp, radius 28 on the open side, `sidebar`, pushes the content).
  Its header is the logo (30dp, radius 7) and "FeatherClip" 21sp bold, then a "Sync on" box,
  nav items 52dp (radius 26, 21dp icon, 15.5sp) for Clipboard history, Devices, Pairing,
  OCR and Settings, and after a divider About, Change log and Quit (red). Wide screens
  (unfolded) show a fixed 176dp sidebar and three columns of clips. The top row is a menu
  button, the search bar (48dp pill, 1.5dp `primary` border and shadow while focused, 15sp)
  and a 48dp Devices button with a 9dp status dot. Filter chips sit below it and the "+"
  FAB (56dp, radius 16) at the bottom right.
- **History cards** (`History.kt`): a staggered grid (12dp gaps). Cards have radius 20, a
  52dp tonal header (kind 15.5sp bold, age 12sp at alpha 0.75), a 34dp badge circle and a
  24dp pin circle, as on the desktop. Image badges are 24dp `#cc1f1f1f` chips. Long press
  opens a bottom sheet of actions. Deleting or cutting a pinned clip asks first in an alert
  dialog ("Delete pinned clip?").
- **Notification sound:** Settings › Sync › *Notification sound* opens a dialog "Tap a sound
  to hear it" with the same seven sounds: rows with a 20dp ring (2dp border, 10dp
  `primary` dot), name 15sp and description 12sp; a tap selects and plays; "Done" closes.

## 12. Never

- New colour schemes, gradients, glass or blur effects, different accent colours, the system
  accent colour.
- A different layout: vertical lists instead of the horizontal tile strip on desktop, tabs
  instead of the sidebar, a popover instead of the dock, a native settings window.
- Redrawn or swapped icons. UI icons are the SVGs in `native/desktop/ui/icons/`; the app
  icon is the owner's artwork.
- A second UI toolkit or a second `.slint` file.
- Anything that looks like CrossPaste.

## 13. How to check a UI change

1. Render before and after: `./build/preview.sh /tmp/before`, change, `./build/preview.sh
   /tmp/after`, and compare every PNG, light and dark. Screens you didn't touch must be
   identical. Commit updated renders to `docs/design/screens/` when the look changes.
2. On the real app: `FEATHERCLIP_SNAPSHOTS=<folder>` renders every screen of the running
   app (including Security and Libraries at 680×2200, 980×1600 and 1400×1200), then quits.
   On Linux, stop the running instance first (it is single-instance).
3. Check at the minimum window size (680×660, `SIZE=680x660 ./build/preview.sh`) that no
   text is cut off, and on Windows, whose font rendering is wider.
4. Report what you compared and on which systems.
