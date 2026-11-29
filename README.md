# FeatherClip

A clipboard history that syncs between your own devices, end-to-end encrypted, with no
server in between. It runs on Linux, macOS and Android.

![History window](docs/design/screens/history-light.png)

## What it does

- Keeps everything you copy: text, links (with previews), images and files. Pin, search
  and filter by kind.
- Opens the history with a shortcut (on macOS, hold ⌘V) or from the top bar icon, and
  pastes the chosen clip into the app you were in.
- Reads text in images (Tesseract on Linux, Apple Vision on macOS), so screenshots are
  searchable and Copy text works on them.
- Emoji and symbol pickers, searchable by name, with a "Most recent" row.
- Syncs with your paired devices on the local network or over the internet. Pairing uses
  a one-time code; everything is encrypted end to end and no account or server is needed.
- Light and dark themes; the same interface on every desktop platform.

| | |
|---|---|
| ![Settings](docs/design/screens/settings-dark.png) | ![Devices](docs/design/screens/devices-light.png) |

## Download

Get the latest build from [Releases](../../releases):

| Platform | File | Needs |
|---|---|---|
| Linux (Ubuntu 22.04 or newer, GNOME) | `featherclip_<version>_arm64.deb` | `sudo apt install ./featherclip_<version>_arm64.deb` |
| macOS (Apple silicon) | `FeatherClip-<version>-macos-arm64.dmg` | macOS 14 or newer. Self-signed: right-click › Open the first time, then allow Accessibility for pasting and hold ⌘V |
| Android (arm64) | `FeatherClip-<version>-android-arm64.apk` | Android 12 or newer |

## Building

[`BUILDING.md`](BUILDING.md) lists the exact tool versions and the steps for each
platform. A clean build of the Linux package matches the released one byte for byte.

## Project layout

| Path | What |
|---|---|
| `native/core` | Rust core: history store, sync, pairing, encryption, previews |
| `native/desktop` | Shared desktop app and the Slint interface (`ui/featherclip.slint`) |
| `native/linux`, `native/macos` | The platform layers |
| `android` | Android app (Kotlin, Compose) on top of the core |
| `assets/icon` | Icon artwork |
| `tools`, `build` | Build, packaging and icon scripts |

For working on the code, read [`START-HERE.md`](START-HERE.md) (state, rules, open work),
[`DESIGN.md`](DESIGN.md) (visual rules) and [`REVIEW.md`](REVIEW.md) (architecture,
threat model, change log). Release notes: [`native/linux/CHANGELOG.md`](native/linux/CHANGELOG.md).
