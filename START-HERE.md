# FeatherClip: start here

FeatherClip is a clipboard-history app that syncs between one person's own devices
(Linux, macOS, Windows, Android), end-to-end encrypted, with no server and no account.
This repository holds the complete source of every app, the build and packaging scripts,
and the notes needed to continue the work or rebuild everything from scratch. Only the
signing keys are left out.

Current release: **0.9.4** (2026-12-30; GitHub release `v0.9.4` has every package).

## 1. Read in this order

1. `START-HERE.md` (this file): owner rules, state, how to work, open work.
2. **`ARCHITECTURE.md`: how every part works**, from the database and the sync protocol
   to each OS layer. Read this before recreating or changing an app.
3. **`DESIGN.md`: the visual rules.** Every desktop platform uses the same interface.
4. `BUILDING.md`: exact tool versions and build steps for every platform and package.
5. `REVIEW.md`: threat model, network endpoints, security findings, and every change since
   0.7.0 with where it lives and how it was verified (§4).
6. `native/linux/CHANGELOG.md`: user-facing release notes (also shown in the apps; copied to
   `android/app/src/main/assets/CHANGELOG.md`).
7. Background, older: `MACOS.md` (how the macOS port was planned), `PLAN-0.5.md` (product
   rules from the multi-platform plan), `AUDIT-0.4.0.md` (owner decisions from an early audit).
8. `PROMPT.md`: a ready-made opening instruction for an AI taking over the project.

## 2. Owner rules (don't break these)

- **Same design everywhere.** The desktop apps compile one Slint file,
  `native/desktop/ui/featherclip.slint`. Don't create another UI (no SwiftUI, AppKit
  views, WinUI, web views, Electron/Tauri, second `.slint` file). Don't change colours,
  fonts, spacing, layout, animations or icons unless the owner asks. A platform difference
  goes through an `in property` with the Linux behaviour as default. Android follows the
  same design in Compose.
- **Original work only.** FeatherClip must never resemble, port or borrow from CrossPaste
  (code, screens, wording). The app name has no suffix.
- **Shares add straight away.** Android Share › FeatherClip never asks for confirmation.
- **Privacy:** never put the owner's name, e-mail, addresses or device details in code,
  requests, logs, commits or releases. Outbound requests use generic User-Agents
  ("FeatherClip Link Preview", "FeatherClip (library update check)").
- **Icons:** `assets/icon/*.svg` is the owner's artwork. Never modify it; render sizes from it.
- **Signing:** the Android keystore (`android/featherclip-release.jks`,
  `android/keystore.properties`) and the macOS certificate stay out of the repository.
- **Sync compatibility:** 0.7.x and later peers must keep syncing. Don't change the wire
  format; add fields with `#[serde(default)]`.
- **Commits and releases only when the owner asks.** Record every change in `REVIEW.md`
  §4 and user-facing ones in the changelog.
- **Releases:** bump `native/Cargo.toml` (`[workspace.package] version`) and
  `android/app/build.gradle.kts` (`versionCode`, e.g. 0.9.1 → 901, and `versionName`), run
  `cd native && cargo update --workspace --offline`, rename the changelog's "Unreleased"
  heading to the version **before** the final builds (the changelog is compiled into the
  apps), copy it to the Android assets, build every package (`BUILDING.md`), and publish a
  GitHub release `vX.Y.Z` with all files, the changelog notes and SHA-256s.
- **Latest libraries,** betas allowed, pinned in `native/Cargo.lock` and the Gradle files.
- **Prove it works.** Clippy with `-D warnings` and the tests must stay green. UI changes
  are checked with real renders (`./build/preview.sh`, `FEATHERCLIP_SNAPSHOTS`), and
  behaviour on real devices. Say plainly what was and wasn't checked.

## 3. State (0.9.4)

| Platform | State |
|---|---|
| Linux (GNOME, Ubuntu 22.04+) | Released, arm64 and amd64 `.deb`. Installed and used daily on a Galaxy Book4 Edge (Ubuntu, GNOME 51) |
| macOS 14+ (Apple silicon) | Released `.dmg`, self-signed ("FeatherClip Dev"). Developer ID signing and notarization need the owner's Apple account |
| Windows 11 | Released for Arm64 (tested on the Book4 Edge) and x64 (built and packaged, not yet run on an Intel/AMD PC). Not code-signed |
| Android 12+ | Released arm64 APK (owner's keystore). Tested on emulators and the owner's phone |

New in 0.9.4: a question before a pinned clip is deleted, free scrolling and pasting by number
in the history window, and RustDesk copies that stay on their computer (`REVIEW.md` §4). GNOME
loads the updated Shell extension after the next login.

New in 0.9.2: a notification sound picker on every platform (sounds generated in
`core/src/sound.rs`, default Low duet), and the Linux history slide animated by GNOME Shell
at the display's refresh rate (extension version 12, `SlideDock`).

## 4. Build, test, check

Exact versions and every platform's steps: `BUILDING.md`. The usual loop, from the
repository root:

```sh
# Linux, in Docker (image: docker build -t featherclip-build build/)
./build/check-linux.sh "cargo clippy --locked -p featherclip -p featherclip-desktop -p featherclip-core --all-targets -- -D warnings"
./build/check-linux.sh "cargo test --locked -p featherclip-core -p featherclip-desktop -p featherclip"
./build/release.sh arm64          # or amd64; WIPES native/dist, so build the .deb first
# macOS (native)
(cd native && cargo clippy --locked -p featherclip-desktop -p featherclip-macos --all-targets -- -D warnings)
./tools/build-macos.sh            # native/dist/FeatherClip.app and the .dmg
# Windows, cross-compiled on the Mac
(cd native && ../tools/cargo-windows.sh clippy --locked -p featherclip-windows --all-targets -- -D warnings)
./tools/build-windows.sh          # Arm64; ./tools/build-windows.sh x64 for Intel/AMD
# Android
./tools/build-android.sh          # needs the release keystore; see BUILDING.md for debug builds
# UI renders without a desktop
./build/preview.sh <folder>
```

Development aids: `FEATHERCLIP_DATA_DIR=<folder>` (separate data), `FEATHERCLIP_DEBUG=1`
(logs), `FEATHERCLIP_SNAPSHOTS=<folder>` (renders every screen of the real app, including
Security and Libraries at several widths, then quits; on Linux stop the running instance
first, it's single-instance).

## 5. Things learned the hard way

- **GNOME has no Wayland data-control protocol**, so the Linux clipboard is observed
  through XWayland (XFixes), and FeatherClip's windows are X11 windows on purpose.
- **XWayland pointer size:** use the scaled `Xcursor.size` that gnome-settings-daemon
  publishes for X clients, and watch it (it can arrive after FeatherClip starts at login).
- **Moving an X11 window every frame is choppy** on a 120 Hz screen. The Linux slide is
  animated by GNOME Shell (`SlideDock`). A changed GNOME extension only loads after the
  user logs out and back in.
- **Slint doesn't size wrapped text by width inside layouts.** `SettingsCard` puts the
  description in a box as tall as the text's wrapped height, and the row's minimum height
  follows its content. Binding the text's width directly causes a binding loop.
- **Windows:** a normal process can't hook keys or paste over elevated apps. The optional
  admin mode runs a copy in Program Files from a scheduled task, and it has to be refreshed
  after each update (Windows asks once). Explorer's Win+V is disabled through
  `DisabledHotkeys` and restored on uninstall.
- **Windows cross-build:** cargo-xwin's own environment breaks ring on Arm64. Use
  `tools/cargo-windows.sh`. `makensis` needs a UTF-8 locale.
- **macOS:** holding ⌘V needs an event tap and Accessibility. A stable self-signed
  certificate keeps that permission across rebuilds.
- **Loupe's AppArmor profile denies `/run/user/**`**, so "Open image" copies live in
  `~/.cache/featherclip/open`.
- **Android share URIs** are readable only through the grant given to `ShareActivity`.
  `adb shell am start --grant-read-uri-permission` can't grant MediaStore URIs, so test
  shares from a real app.
- **Pairing waits for a person:** every read on a `Channel` has a 3 s limit, so waits for
  an answer use `Channel::wait_for_data`. Tests stay offline, so test the internet path for
  real (`native/core/examples/node.rs`, `join <code>`, against the Android emulator).
- `build/release.sh` deletes `native/dist`. Copy packages out before the next build.

## 6. Open work

| Item | State | Notes |
|---|---|---|
| Native clipboard observation on Wayland | Blocked on GNOME | Needs `ext-data-control-v1`. Would help KDE only; keep the XFixes path |
| Encrypt local history and device identity | Needs owner decisions | Keyring/Keystore, FTS5, migration, recovery, background sync while locked |
| First-run privacy choices (link previews, internet relay) | Needs owner decisions | Keep saved preferences on upgrade. Related: S1 in `REVIEW.md` |
| Code signing (Developer ID + notarization, Windows Authenticode) | Needs the owner's accounts | |
| Windows x64 and Linux amd64 on real hardware | To test | Built and packaged since 0.9.1 |
| KDE and other desktops | Untested | Tray uses StatusNotifierItem outside GNOME |
| Security findings S1 (stable iroh id) and S11 (library update check) | Open | `REVIEW.md` §6 |

## 7. Repository layout

| Path | Contents |
|---|---|
| `native/core/` | Rust core shared by every platform: storage, sync, pairing, Noise, iroh relay, link previews, HTTP, OCR downloads, sounds |
| `native/desktop/` | Shared desktop app: the Slint UI, `App`, screens, the `Platform` trait |
| `native/linux/` | Linux layer, GNOME Shell extension (`gnome-extension/`), `.deb` packaging, changelog |
| `native/macos/` | macOS layer (AppKit) |
| `native/windows/` | Windows layer (Win32), icon, manifest, NSIS installer script |
| `native/android/` | Rust JNI library for the Android app |
| `android/` | Android app (Kotlin, Compose), Gradle build (keystore excluded) |
| `assets/icon/` | The owner's icon artwork (SVG) |
| `docs/` | README screenshots and UI renders (`docs/design`) |
| `mockups/` | Approved early mockups (content may be older than the code) |
| `tools/` | Platform build scripts, icon renderer, emoji and library list generators, UI preview |
| `build/` | Docker image and Linux build/check/release/preview scripts, Unicode data, macOS test helpers |
