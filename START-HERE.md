# FeatherClip 0.7.2: hand-off for the next developer

You are taking over development of FeatherClip, a clipboard-history app that syncs between the owner's own devices (Linux desktop and Android) with end-to-end encryption and no server. This bundle holds the complete current source. Version 0.7.2 is built, tested and installed on the owner's devices. Your job is to continue from here: the open work is listed in section 4.

## 1. Read in this order

0. `PROMPT.md`: the task and working rules, written to be pasted as the opening instruction.
1. `START-HERE.md` (this file): owner rules, current state, how to build, what is open.
2. **`DESIGN.md`: the visual rules. Every desktop platform uses the same interface; read it before touching any UI.**
3. **`MACOS.md`: how to build the macOS app (reuse the Rust core and the Slint UI; replace only the OS layer).**
4. `REVIEW.md`: architecture, code map, threat model, network endpoints, every change in 0.7.0 to 0.7.2, and the security findings S1–S13 with their status.
5. `AUDIT-0.4.0.md`: an earlier audit; its owner decisions still apply.
6. `PLAN-0.5.md`: the original multi-platform plan and product rules (macOS and Windows are still to come).
7. `native/linux/CHANGELOG.md`: user-facing release notes (copied to `android/app/src/main/assets/CHANGELOG.md` at each release).

## 2. Owner rules (do not break these)

- **Same design everywhere.** New platforms reuse `native/desktop/ui/featherclip.slint` and its colours, font, icons and layout (`DESIGN.md`). Do not invent a new look, use native AppKit/SwiftUI/WinUI controls, or redraw the icons. Compare your screenshots with `docs/design/screens/` before calling UI work done.
- **Original work only.** FeatherClip must never resemble, port or borrow from CrossPaste (code, screens, wording). The app name has no suffix.
- **Shares add straight away.** Android "Share › FeatherClip" must not ask for confirmation (an external review proposed a dialog; the owner rejected it).
- **Privacy:** never put the owner's name, e-mail or home addresses in code, requests or bundles. Outbound requests use generic User-Agents ("FeatherClip Link Preview", "FeatherClip (library update check)").
- **Signing:** the release keystore (`android/featherclip-release.jks`, `android/keystore.properties`) is deliberately not in this bundle. Build the debug variant, or ask the owner to sign.
- **Commits:** the code is in a private GitHub repository. Commit only when the owner asks. Also record every change in `REVIEW.md` section 4 and the changelog.
- **Releases:** bump `native/Cargo.toml` (workspace version) and `android/app/build.gradle.kts` (`versionCode`: 0.7.2 → 702, and `versionName`), update `Cargo.lock`, add a changelog entry, and copy it to the Android assets.
- **Latest libraries,** betas allowed (`PLAN-0.5.md`).
- **Verify on real UI** before calling a UI change done (emulator for Android, the desktop for Linux) and say plainly what was and wasn't checked.

## 3. Current state (2026-11-29)

- **macOS port, step 1 done:** the shared desktop code lives in `native/desktop/` (crate `featherclip-desktop`: the Slint UI, `App`, screens, previews, characters, the `Platform` trait). `native/linux/` is the Linux layer on top. Linux is unchanged in behaviour: clippy clean, tests Linux 13 + desktop 1 + core 27 (2 ignored), preview renders byte-identical, `.deb` builds. See `REVIEW.md` §4 "Unreleased".
- **macOS port, step 2 done:** `native/macos/` (crate `featherclip-macos`) opens the main window (traffic lights on the sidebar) and the history window (bottom of the pointer's screen, all Spaces). Everything else reports "Not available on macOS yet". Build: `cd native && cargo build -p featherclip-macos`; screenshots without Screen Recording: `FEATHERCLIP_SNAPSHOTS=<folder> FEATHERCLIP_DATA_DIR=<scratch> target/debug/featherclip-macos`.
- **macOS port, step 3 done:** clipboard history, copy/cut/paste (Accessibility), hold ⌘V (Settings › Shortcuts: switch and 300 ms–1 s hold time) plus an optional key shortcut through one event tap, menu bar icon, single instance (Unix socket), launch at login. Dev builds: `build/step3/FeatherClip.app`, signed with "FeatherClip Dev" so Accessibility survives rebuilds.
- **macOS port, steps 4 to 6 done:** sync works (owner checked). Vision OCR, Add file panel, chime, drag-out, icon. `tools/build-macos.sh` builds `native/dist/FeatherClip.app` and the DMG (self-signed "FeatherClip Dev"). Installed in /Applications; the DMG is in `~/Claude AI/apps/featherclip`. Open: Developer ID signing and notarization (needs the owner's Apple account).
- **macOS decisions (owner, 2026-11-29):** default history shortcut on macOS is holding ⌘V for longer than 500 ms, with a switch in Settings and a hold time from 300 ms to 1 s (needs an event tap and Accessibility permission; a quick ⌘V then pastes on key-up). Development builds are signed with the self-signed "FeatherClip Dev" certificate in the owner's login keychain; ask before anything involving the Apple account.

Earlier (2026-11-26):

- Clippy clean with `-D warnings --all-targets`. Tests: core 27 passed (2 ignored, internet only), Linux 14 passed.
- Android release build succeeds (minSdk 31, targetSdk 37). Shares, the image picker, Libraries and About were checked on an API 36 foldable emulator.
- Linux `.deb` (arm64) installed on the owner's GNOME laptop; the new history-window icon was checked there.
- Release hashes: `REVIEW.md` section 3.

### Build and test

From the repository root (details and the icon/relay commands: `REVIEW.md` section 3). Include `-p featherclip-desktop` in the clippy and test commands:

```sh
./build/check-linux.sh "cargo clippy --locked -p featherclip -p featherclip-desktop -p featherclip-core --all-targets -- -D warnings"
./build/check-linux.sh "cargo test --locked -p featherclip-core -p featherclip-desktop -p featherclip"
./build/release.sh arm64            # Docker; writes native/dist/featherclip_<version>_arm64.deb
./tools/build-android.sh            # cargo-ndk (arm64, API 31) + Gradle assembleRelease; needs the keystore
cd android && ./gradlew assembleDebug   # without the keystore (run build-android.sh's cargo-ndk step first)
```

- `build-android.sh` sources the owner's env script when present and copies the APK to `~/Downloads`; outside that machine, set `JAVA_HOME`, `ANDROID_HOME` and `ANDROID_NDK_HOME` yourself.
- Before `release.sh`, touch `native/desktop/build.rs` so the packaged changelog is refreshed (the build script moved there in macOS step 1).
- Update `Cargo.lock` offline after a version bump: `cd native && cargo update --workspace --offline`.
- Icons are rendered from `assets/icon/*.svg` by `tools/icons/render-icons.js`; run `npm ci` in `tools/icons` first (it needs Playwright's Chromium). The SVGs are the owner's artwork: don't modify them.

### Things learned the hard way

- **GNOME has no Wayland data-control protocol** (GNOME 51 advertises only `wl_data_device_manager` and `zwp_primary_selection_device_manager_v1`). Clipboard observation goes through XWayland/XFixes there; that is why item 1 below is blocked.
- **Loupe's AppArmor profile denies `/run/user/**`**, so desktop "Open image" copies live in `~/.cache/featherclip/open`.
- **Android share URIs** are readable only through the grant given to `ShareActivity`; keep the activity alive until the read finishes (it does, via `lifecycleScope`).
- `adb shell am start --grant-read-uri-permission` cannot grant MediaStore URIs; test shares from a real app (Gallery) instead.
- The pairing test relies on `cfg(test)` values (3 failures, 50 ms pause, no internet); the app uses 20 and 2 s.
- Pairing waits for a person: every read on a `Channel` has a 3 s limit, so anything that waits for an answer must use `Channel::wait_for_data`. Test the internet path for real (Mac node ↔ Android emulator: `core/examples/node.rs`, `join <code>`), because tests stay offline.

## 4. Open work

Status after two external reviews (their findings are merged; see `REVIEW.md` "0.7.2"). Suggested order: 3, then 5 and 4 once the owner decides. 0.8.0 also replaced pairing (8-character code, network search, internet fallback, Allow step): see `REVIEW.md` "0.8.0".

| # | Item | Status | Entry points | Notes |
|---|---|---|---|---|
| 1 | Observe clipboard natively on Wayland | **Blocked on GNOME** | `native/linux/src/clipboard.rs` (`ClipboardService::start`, `PollSchedule`) | Needs `ext-data-control-v1` / `wlr-data-control`; GNOME lacks both. Could help on KDE only; keep the XFixes path and the backing-off poll as fallback. |
| 2 | Keyboard navigation that respects focus in the history window | **Done** | `native/desktop/ui/featherclip.slint` (`handle-navigation`), `desktop/src/keyboard_tests.rs` | Search and clips are two keyboard zones (Up/Shift+Tab and Down/Tab switch); see `REVIEW.md` §4. |
| 3 | Load sync payloads only when the peer asks for them | Feasible | `native/core/src/sync.rs` (`outgoing`, `push`), `sync_tests.rs` | Send the header first; read body/image BLOB only after a "full" reply. Must stay compatible with 0.7.x peers and handle edits/deletes between header and fetch. |
| 4 | Encrypt local history and device identity | Needs owner decisions | `history.rs Store::open`, `devices.rs State::open`, `storage.rs`, `engine.rs` | Keyring (Linux) / Keystore (Android); FTS5, WAL/SHM, migration, recovery and background sync while locked. Ask the owner about recovery before building. |
| 5 | First-run privacy choices (link previews, internet relay) | Needs owner decisions | `devices.rs Options::from_store`, `INTERNET_PREFERENCE`, `link_preview.rs`, Linux `previews.rs`, Android `History.kt rememberPreview` | Keep explicit saved preferences on upgrade. Related: S1, the stable iroh endpoint id. |
| 6 | Standalone UI preview | **Done** | `tools/ui-preview`, `build/preview.sh` | Renders the real Slint UI headless, natively on macOS or Linux: `./build/preview.sh docs/design/screens`. Keep its sample data in step with the UI structs. |
| 7 | Device validation and resource measurements | Needs hardware | — | Android 12 device, Galaxy Z Fold 7, KDE session; idle wakeups and peak memory vs 0.7.1. |
| — | macOS app | **Done** (0.7.2 dev build; Developer ID and notarization pending the owner) | `MACOS.md`, `DESIGN.md`, `native/desktop/src/lib.rs` (`Platform`) | Apple silicon, macOS 14+. Same UI as Linux. `native/macos/`. Build: `tools/build-macos.sh`. |
| — | Windows app | **Released in 0.9.0** (cross-compiled; tried on a Galaxy Book4 Edge) | `native/windows/`, `tools/build-windows.sh`, `REVIEW.md` §4 "Windows" | Arm64, Windows 11. Same UI. Default shortcut: Win+V (no hold Ctrl+V on Windows). Optional "Work over administrator windows" setting (scheduled task with admin rights). Open: code signing. |

Also open from `REVIEW.md` section 6: S1 (stable iroh id, privacy) and S11 (owner may want the library update check removed).

## 5. Bundle layout

| Folder | Contents |
|---|---|
| `native/core/` | Rust core shared by every platform: storage, sync, pairing, Noise transport, iroh relay, link previews, HTTP, OCR downloads |
| `native/windows/` | Windows desktop app (Win32 layer on `desktop/`), icon, manifest, NSIS installer script |
| `native/linux/` | Linux desktop app (Rust and Slint), GNOME Shell extension (`gnome-extension/`), `.deb` packaging, changelog |
| `native/android/` | Rust JNI library used by the Android app (`engine.rs`) |
| `android/` | Android app (Kotlin, Jetpack Compose), manifest, resources, Gradle build (keystore excluded) |
| `assets/icon/` | The owner's icon artwork (SVG) |
| `docs/design/` | Renders of the current UI (`screens/`, light and dark) and the approved mockups for macOS, Linux and Windows |
| `mockups/` | All approved 0.5 mockups (Android, desktop); content may be older than the code |
| `tools/` | Icon rendering, emoji and library list generators, Android build script, UI preview tool, mockup renderer |
| `build/` | Docker-based Linux build, check, release and preview scripts |
| `SHA256SUMS` | Checksums of every file in the bundle |

`native/Cargo.lock` and the Gradle files pin every dependency version.
