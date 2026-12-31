# FeatherClip: guide for reviewers

This document is for someone (a person or another AI) who wants to check what changed in each version since 0.7.0 and look for security flaws. How the apps work is in `ARCHITECTURE.md`; build steps and tool versions are in `BUILDING.md`. It covers what the app is, where the code lives, how to build and test it, what each change touched, the threat model, the network endpoints, and the author's own security findings, both fixed and open.

Older audit: `AUDIT-0.4.0.md`; its findings are fixed or listed there as owner decisions. User-facing release notes: `native/linux/CHANGELOG.md`, which is copied to `android/app/src/main/assets/CHANGELOG.md`.

## 1. What the app is

FeatherClip keeps a searchable clipboard history (text, links, HTML, images, files) and syncs it between the owner's own devices. There is no account and no FeatherClip server.

- **Linux desktop:** Rust and Slint, packaged as a `.deb` (arm64, amd64), with a GNOME Shell extension for the top bar, paste and the history slide.
- **macOS and Windows:** the same Slint UI and desktop code (`native/desktop`) over an AppKit or Win32 layer. `.dmg`; NSIS installer and zip (Arm64, x64).
- **Android:** Kotlin and Jetpack Compose UI over the same Rust core, through JNI. Target device: Galaxy Z Fold 7.
- **Sync:**
  - The Noise IK channel runs over TCP (port 24940 by default).
  - Paired devices exchange addresses and follow each other with an encrypted UDP beacon.
  - When no direct path works, the same Noise channel is carried over iroh (QUIC). iroh tries hole punching first and falls back to n0's public relays.
- **OCR:** Tesseract on Linux, Vision on macOS, Windows OCR, ML Kit on Android. The language files are pinned by SHA-256.

## 2. Code map

| Path | What |
|---|---|
| `native/core/src/peer_transport.rs` | Noise handshakes: `Noise_IK_25519_ChaChaPoly_BLAKE2s` for sync, `Noise_XXpsk0_…` for pairing, with SPAKE2 turning the 8-character code into the PSK. Record limits; 10 s handshake and 120 s transfer budgets. |
| `native/core/src/devices.rs` | Device hub: listener and admission control, worker pool, pairing window and code attempts, hello exchange (addresses and iroh id), address learning, beacon, reachability, internet fallback (`via_relay`, `connect_any`). |
| `native/core/src/relay.rs` | iroh endpoint (`presets::N0`). It accepts only allowed iroh ids and bridges each QUIC stream to the local TCP sync listener. |
| `native/core/src/beacon.rs` | Private beacon: 16-byte nonce plus 8 slots × 12-byte tags. Only paired devices can recognise it. |
| `native/core/src/sync.rs` | State-based sync: change log, tombstones (90 days), batches, file chunks. |
| `native/core/src/history.rs` | SQLite store (0600 files, `secure_delete`, FTS5), clip validation, `remove_where` / `remove_ids`. |
| `native/core/src/storage.rs` | Cleanup rules (old images, size limit, Clear unpinned) and the new `cleanup-everywhere` option. |
| `native/core/src/http.rs` | Minimal HTTPS client (rustls with webpki roots, TLS 1.2/1.3). Public addresses only, each redirect hop re-validated. |
| `native/core/src/link_preview.rs` | Link previews: size and time limits, tracking parameters stripped. |
| `native/core/src/about.rs` | About text (`DESCRIPTION`) and the library list. `check_libraries` queries crates.io and Maven when the user asks. |
| `native/desktop/src/app.rs` | Shared desktop app (since step 1 of the macOS port): `App` state, every screen's behaviour, `open_image`, start-up (`run`). |
| `native/desktop/src/lib.rs` | The `Platform` trait each desktop OS implements, `EventMessage`, `Events`, `Shortcut`. |
| `native/windows/src/main.rs` | Windows `Platform` (clipboard, keyboard hook, dock, tray, single instance) and the command line. |
| `native/linux/src/main.rs` | Linux `Platform` (clipboard, paste, dock, tray, D-Bus, cursor-restart timer) and the command line. |
| `native/linux/src/cursor.rs` | Pointer size and theme for XWayland, plus the new watcher and restart. |
| `native/desktop/src/characters.rs` | New: rows for the virtualized emoji and symbol pickers. |
| `native/desktop/src/screens.rs` | Settings and About pages. |
| `native/desktop/ui/featherclip.slint` | UI. The `Characters` component is now a `ListView`. |
| `native/linux/package-deb.sh` | Packaging (pixmap, hicolor icons, GNOME extension). |
| `native/android/src/engine.rs` | JNI operations used by the Android UI. |
| `android/app/src/main/java/app/featherclip/ui/ImageApps.kt` | New: Android "Open image with" picker (Just once / Always). |
| `android/app/src/main/java/app/featherclip/ui/Main.kt` | Root UI; `openImage`. |
| `android/app/src/main/java/app/featherclip/ui/Screens.kt` | Settings, Storage and About pages. |
| `android/app/src/main/AndroidManifest.xml` | Permissions, exported components, FileProvider, `<queries>`. |
| `android/app/src/main/res/xml/file_paths.xml` | FileProvider roots. |
| `assets/icon/featherclip.svg`, `assets/icon/featherclip-topbar.svg` | The owner's icon artwork, unmodified (byte-identical to what was supplied). |
| `tools/icons/render-icons.js` | Renders every icon from those two SVGs. |

## 3. Build and test

All paths are relative to the repository root. On the owner's machine an env script sets `JAVA_HOME`, `ANDROID_HOME` and the cache folders first; elsewhere, set those yourself.

```sh
# Linux (Docker, arm64): lints and tests
./build/check-linux.sh "cargo clippy --locked -p featherclip -p featherclip-desktop -p featherclip-core --all-targets -- -D warnings"
./build/check-linux.sh "cargo test --locked -p featherclip-core -p featherclip-desktop -p featherclip"
# Release .deb (also runs the tests and a path-leak count): native/dist/featherclip_<version>_arm64.deb
./build/release.sh arm64
# Internet relay test (needs network): from native/
CARGO_TARGET_DIR=../build/mac-target cargo test -p featherclip-core --lib relay -- --ignored
# Android APK (cargo-ndk, then Gradle); copies the APK to ~/Downloads
./tools/build-android.sh
# Icons, rendered from assets/icon
cd tools/icons && npm ci && node render-icons.js   # needs Playwright's Chromium
```

Every platform's build steps and the exact tool versions: `BUILDING.md`. Release files and their SHA-256s are on each GitHub release.

## 4. Changes

### 0.9.4: pinned clips, scrolling, number keys, paste timing, remote copies, Mac memory, libraries

Not released yet. The sync protocol and wire format are unchanged. The database gains one table (`local_clips`), created on opening. The tables describe the checks of each part before they were combined. The owner tested this build on Windows and reported it working.

#### Asking before a pinned clip is deleted or cut

| Change | Where | Verified |
|---|---|---|
| Deleting (menu, Delete or Backspace) or cutting a pinned clip, or deleting marked clips with a pinned one among them, opens a question first. Return confirms; Escape or a click outside cancels; a held key never answers it, and the key that answered does nothing more until it is let go, also where repeats arrive as new presses (remote desktops); it closes with the history window, and scrolling does nothing while it is open. Unpinned clips are deleted right away | `desktop/ui/featherclip.slint` (`request-remove`, `request-cut`, `confirm-open`), `desktop/src/app.rs` (`marked-pinned-count`), `desktop/src/dock.rs`, each platform's `HistoryDock` | `holding_delete_asks_for_a_pinned_clip_and_steps_over_the_others`, `deleting_marked_clips_asks_when_one_is_pinned`, `the_menu_asks_and_nothing_scrolls_behind_the_question` |
| Android asks in an alert dialog | `ui/AppState.kt`, `ui/Main.kt`, `ui/Screens.kt` | Android build |

#### Free scrolling in the history window

| Change | Where | Verified |
|---|---|---|
| Wheel and touchpad motion becomes a distance along the strip instead of one step per event, so nothing is dropped between steps. A touchpad gesture keeps its axis; fast wheel notches pass up to twice as many clips. The selection moves only to stay on screen, and the next page loads a screen early | `desktop/src/dock.rs` (`HistoryScroll::advance`), `featherclip.slint` (`scroll-history`, `place-strip`) | `dock::tests`, `scrolling_moves_the_strip_and_keeps_the_selection_on_screen` |
| Linux: wheels that count in finer steps than eighths of a notch (1/15, for example) are told from touchpads by amounts a touchpad can't report under XWayland. A wheel that only makes steps a touchpad makes too (tenths, twentieths of a notch) still scrolls like a touchpad | `dock.rs` (`fine_wheel`) | `fine_wheel_steps_add_up_and_touchpads_stay_touchpads`; not tried with such a mouse |
| With every clip on screen, one wheel notch moves the selection by one clip at any sensitivity | `featherclip.slint` (`scroll-history`) | `scrolling_moves_the_strip_and_keeps_the_selection_on_screen` |

#### Paste timing, remote copies, number keys, forget question, Mac memory

| Change | Where | Verified |
|---|---|---|
| macOS and Windows paste only once the previous app is in front and no key that changes the shortcut is held (checked every 10 ms, pressed after a 40 ms settle). After 1 s nothing is pressed; the status, and a few words next to the menu bar icon or a silent Windows notification, say to paste by hand. Before: a fixed 120 ms, then the keys went to whatever was in front. A newer paste, or opening the history, cancels an older wait | `desktop/src/paste_wait.rs`, `macos/src/main.rs`, `windows/src/main.rs`, `win.rs` (`in_front`) | unit tests of the decision (`paste_wait::tests`); three real pastes on macOS. The owner tried 0.9.4 on Windows and reported that everything looks fine |
| Linux waits up to 1 s instead of 300 ms (X11) and 650 ms instead of 500 ms (GNOME extension; its caller's D-Bus timeout is 700 ms) for the same conditions, because Ctrl can still be held after Ctrl + number | `linux/src/paste_input.rs`, `gnome-extension/extension.js` (version 13) | Linux tests |
| RustDesk copies (format `dyn.com.rustdesk.owner`) are kept in the history but never enter `changes`; deleting one writes only a local tombstone. Existing clips are left alone; a normal copy or a peer's copy makes it ordinary, except for private text, which stays private and never syncs. On Linux, content whose owner doesn't say which formats it offers counts as RustDesk's (`offered_source`). When an edit elsewhere ends in brought text that is private here, the merged clip stays private with its expiry (a private peer clip brings its own) | `core/src/history.rs` (`Source`, `write`), `sync.rs` (`adopt`, `outgoing`, `delete_clip`), clipboard readers of the three desktops | `remote_desktop_clips_stay_on_this_device`, `remote_desktop_copies_leave_existing_clips_alone`, `a_normal_copy_makes_a_remote_desktop_clip_ordinary`, `older_histories_gain_the_local_clip_table`, sync: `remote_desktop_clips_never_reach_other_devices`, `a_peers_copy_turns_a_remote_desktop_clip_into_an_ordinary_one`, `an_edit_that_ends_in_brought_private_text_keeps_it_private`, `…_with_private_sync_on`; Linux: `only_content_whose_owner_doesnt_answer_counts_as_rustdesks` |
| Universal Clipboard echoes of a clip that is already there change nothing | `macos/src/pasteboard.rs`, `history.rs` | core tests, pasteboard unit test |
| Ctrl/⌘ + 1–9 pastes that clip, counted from the first one entirely on screen (`first-numbered`) and only as far as clips are entirely on screen (`numbered-count`), both used by the badges and the keys; a number without a badge does nothing. Badges while the key is held. Nothing is pasted behind the pinned clip question. The clip is chosen when the number goes down and pasted when it is let go: the history keeps the keyboard until then, so the key's repeats don't reach the app behind (they can if the person clicks another app with the key still down; nothing is pasted then). Escape while holding cancels. A closing history takes no more keys | `desktop/src/dock.rs` (`HistoryInput`), `featherclip.slint` | `the_modifier_with_a_number_pastes_that_clip`, `a_held_number_pastes_once_when_let_go`, `numbers_count_from_the_first_clip_on_screen`, `only_clips_entirely_on_screen_have_a_number`, `numbers_do_nothing_behind_a_question`; held for 1.5 s with sent key events on macOS: one paste, no number key in the target window. Linux: the same with sent key events in a container (X11) and a headless GNOME session (Wayland), also for a number without a badge. The owner tried 0.9.4 on Windows and reported that everything looks fine |
| Dark mode: the text of the filled red button (Forget, Delete unpinned) is `g-red-bg` instead of white, which had a contrast of about 1.7:1. Light mode unchanged | `featherclip.slint` (`PillButton`) | renders |
| macOS memory while hidden: a hidden window's last picture is dropped after 2 s, SQLite's page cache is released when the history closes, and blocks of 256 KB or more are mapped directly, so freed picture buffers go back to macOS at once (its allocator kept 20 to 28 MB of them). `malloc_zone_pressure_relief` was tried and freed nothing. Trade-off: a redraw's buffer costs up to about 0.5 ms more on a very large Retina display | `macos/src/appkit.rs` (`release_when_hidden`), `macos/src/memory.rs`, `desktop/src/app.rs` (`on_closed`) | `memory::tests`; footprint of old and new side by side, 360 clips of which 60 large images, one 1920×1200 display, 2 min idle: after a background start 22.0 → 22.5 MB, after the history 54.5 → 32.5 MB, after the main window 44.3 → 33.1 MB |
| Forgetting a paired device asks first; Escape, Return and a click outside cancel. It shares its card with the pinned clip question (`QuestionCard`). Android already asked | `featherclip.slint` | `forgetting_a_device_asks_first` |

#### Library update

Every direct Rust crate and Android library moved to the newest version that works with the others. The sync protocol, wire format and interface are unchanged.

| Change | Where | Verified |
|---|---|---|
| Rust: rusqlite 0.44 (SQLite 3.55), if-addrs 0.16, windows and windows-core 0.101, windows-sys 0.101, iroh 1.7, zbus 6.9, tokio 1.55, rustls 0.23.49, snow 0.10.3, and every compatible update in `Cargo.lock`. This closes the five advisories `cargo audit` reported against 0.9.3 (snow, curve25519-dalek, three in serde_json); seven "unmaintained" notices on indirect crates remain | `native/Cargo.lock`, `core/Cargo.toml`, `linux/Cargo.toml`, `windows/Cargo.toml` | Clippy and tests on macOS and Linux arm64, Clippy for Windows Arm64 and Linux amd64, release builds; pairing and sync against a 0.9.3 node, both ways, on one Mac, between two containers with their own addresses, and over the internet; a 0.9.3 database opened by the new build and back; the macOS screens rendered by both builds are identical except for the version numbers and the storage size; the Linux app starts and renders every screen under Xvfb (not checked on a GNOME desktop) |
| Windows strings from the system (`HSTRING`) no longer convert with `to_string`; OCR uses `to_string_lossy`, which decodes them the same way | `windows/src/ocr.rs` | Windows Clippy and release builds (Arm64, x64). Nothing in the Windows update was run on a Windows PC |
| rustls marks its ring provider deprecated for lacking post-quantum key exchange. It stays (the lint is acknowledged in place): aws-lc-rs would add a second C crypto library to every build | `core/src/http.rs` | Clippy |
| Held back: fontique 0.12 (must match the version inside Slint 1.19.1) and rustls 0.23 (iroh uses it; 0.24 is only a development release) | `linux/Cargo.toml`, `core/Cargo.toml` | `cargo tree` |
| Android: Gradle 9.9.4, Android Gradle plugin 9.7.0-alpha01, Kotlin Compose plugin 2.5.20-Beta1, Compose BOM alpha 2026.12.01, core-ktx 1.20.0, lifecycle 2.12.0-rc01, CameraX 1.8.0-alpha01, zxing 3.6.0, tesseract4android 4.9.0. `targetSdk` stays 36 and `compileSdk` 37.2 | `android/build.gradle.kts`, `android/app/build.gradle.kts`, `gradle-wrapper.properties` | Release build with R8 (test signature) on an Android 16 emulator: starts without crashes; share, search, camera preview, OCR of a picture, and pairing and two-way sync over the internet with a 0.9.3 node. QR reading checked with the zxing library on the Mac, not through a phone camera |

### 0.9.3: fixes from the 0.9.2 audit handoff

The sync protocol and wire format are unchanged. No colour, spacing, layout or animation changed. Items from the handoff that were already handled, or need the owner's decision, are listed after the table.

| Change | Where | Verified |
|---|---|---|
| Sync accepts a peer as reachable (learns its address, marks it online, wakes its worker) only after its first encrypted frame decrypts. Before, a replayed Noise IK first message from another address was enough to replace a paired device's known addresses | `core/src/devices.rs` (`accept`) | sync and pairing tests |
| A clip merged by content under a peer's smaller id keeps its privacy row (`private_clips.uid` moves with it), and a peer's update of a private clip keeps its text out of the search index and, if it never left this device, out of the change log. Before, the merged row lost its privacy: shown in clear, searchable, no expiry | `core/src/sync.rs` (`apply`, `keep_private`) | `sync::tests::merging_a_private_clip_keeps_it_private` |
| Private text gets a random clip id (a content-derived id is an unkeyed hash of the text), and the local tombstone left when private text that never left this device is deleted or expires stores no fingerprint. After expiry the write-ahead log is checkpointed and truncated, so the text doesn't linger in `history.sqlite3-wal` | `core/src/history.rs` (`write`, `remove_expired`), `core/src/sync.rs` (`delete_clip`) | `local_private_text_leaves_only_a_local_tombstone` |
| Defence in depth for private links: `Store::preview_url` and the Android `linkPreview` request refuse private clips (and the Android one anything but links). The history rows already showed private clips as text, so no preview was requested | `core/src/history.rs`, `android/src/engine.rs` | core tests |
| Index `history_newest(saved_at DESC, id DESC)` for the newest-clip check on every capture, which otherwise read every row (and `saved_at` sits after the image in each row) | `history.rs Store::open` | `newest_clip_uses_its_index` |
| HTTP: a redirect from HTTPS to HTTP is refused; single-label and local-only names (`.local`, `.lan`, `.home.arpa`, …) are refused before any lookup | `core/src/http.rs` | `local_names_are_never_looked_up` |
| Link previews also skip links with long opaque query values or path segments with dots/percent signs (JWTs) and action paths (logout, revoke, approve, decline, delete, unsub) | `core/src/link_preview.rs` (`is_sensitive`) | `skips_links_that_carry_secrets_or_actions` |
| Beacon secret: an all-zero X25519 result (low-order key) is refused | `core/src/peer_transport.rs` (`shared_secret`) | core tests |
| Sync listener sets `SO_REUSEADDR` only on Unix: on Windows it lets another program bind the same port | `core/src/devices.rs` (`listen_tcp`) | Windows clippy |
| Windows: `CanIncludeInClipboardHistory` is read as the DWORD it is (first four bytes). `GlobalSize` can report a larger block whose padding made the all-zero check fail | `windows/src/clipboard.rs` (`history_excluded`) | unit test |
| Linux: when an X11 clipboard owner doesn't answer the TARGETS query (asked twice: 150 ms, then 500 ms), new text is kept as private text instead of ordinary history (fail closed). Images keep the old behaviour. With no X11 connection at all nothing changes | `linux/src/clipboard.rs` | `an_external_copy_can_repeat_a_quiet_offer` |
| Linux: `--toggle-history` asks a running FeatherClip first; the pointer setup (X resources, maybe `gsettings`, up to 4 s at login) runs only in the process that becomes FeatherClip, which re-executes itself to do it before any thread exists | `linux/src/main.rs`, `linux/src/cursor.rs` (`fresh_start`, `start_fresh`) | Linux clippy and tests |
| Android: no Edit for private clips (keyboards learn from editable fields); the Edge panel doesn't copy private text while the phone is locked; the notification route for one-time codes needs `RECEIVE_SMS` like the Settings switch; `dataExtractionRules` exclude everything from cloud backup and device-to-device transfer (`allowBackup=false` doesn't cover D2D on Android 12+, and `devices.json` holds the device key); Settings text about sensitive text and background capture made accurate | `ui/History.kt`, `EdgePanel.kt`, `OtpReceiver.kt`, `AndroidManifest.xml`, `res/xml/data_extraction_rules.xml`, `ui/Screens.kt` | Android build |
| macOS, Windows and Android release builds remap this machine's paths (repository, cargo cache, toolchain, home) like the Linux build, and fail if a path is left (`tools/remap-paths.sh`, `tools/check-path-leaks.sh`) | `tools/build-macos.sh`, `tools/cargo-windows.sh`, `tools/build-windows.sh`, `tools/build-android.sh` | builds on the Mac |
| Test strings and notes use a made-up verification text instead of a real one | `core/src/otp.rs`, `REVIEW.md`, `OtpReceiver.kt` | otp tests |
| Link previews parse only the page head when it has a title (pages are up to 2 MiB); `compact` builds no intermediate strings; `visible_text` walks the DOM once instead of every text node's ancestors | `core/src/link_preview.rs`, `core/src/clipboard_markup.rs` | `reads_the_head_and_falls_back_to_the_body`, `visible_text_skips_scripts_styles_and_templates_at_any_depth` |
| `public_ip` also refuses AS112/AMT anycast ranges (192.31.196/24, 192.52.193/24, 192.175.48/24, 2620:4f:8000::/48) | `core/src/http.rs` | `special_purpose_ranges_are_not_public` |
| Saved file names: direction overrides removed, trailing dots/spaces trimmed, Windows device names (CON, COM1, …) prefixed; image names for open/drag go through the same cleanup; a symlink inside the save folder is copied, not referenced | `core/src/files.rs` (`sanitize_name`, `add`), `history.rs image_file_name` | `sanitized_names_are_safe_on_every_platform` |
| One-time codes: WebOTP lines need a real host (`@bob #2026` no longer counts), keyword phrases are matched with byte-preserving ASCII lowercase, a number right after a lone `-` is skipped | `core/src/otp.rs` | otp tests |
| SQLite: `set_auto_ocr`, `finish_image_ocr` and `inherit_preferences` take the write lock up front (`IMMEDIATE`), `image_for_ocr` sets `trusted_schema=OFF`, page cache 4 MiB | `core/src/history.rs` | core tests |
| Validation and fingerprints (which decode images) run before `BEGIN IMMEDIATE` in `insert`, `capture`, `import` and sync `apply` | `core/src/history.rs`, `core/src/sync.rs` | core and sync tests |
| Sync `push` saves the peer cursor once per batch of 32 and when the exchange stops, not once per clip | `core/src/sync.rs` | sync tests |
| Transport: frame length and data go out in one write; receive buffers are allocated once at the announced size; `connect_any` tries the first address alone for 150 ms before starting threads for the others | `core/src/peer_transport.rs`, `core/src/devices.rs` | sync and pairing tests |
| Pairing: refusing a device counts as a failed attempt (pause, and pairing closes after 20); a hello that changes only the primary address is saved | `core/src/devices.rs` (`welcome`, `update_from_hello`) | pairing tests |
| About › Security: 8-character code, how wrong codes are handled, and pairing-time discovery described as they work | `core/src/about.rs` | review |
| Desktop: private text opens read-only in the detail window, which closes when that text expires | `desktop/src/app.rs` | desktop tests |
| Linux: the sound file falls back to the 0700 data folder instead of `/tmp`; a link clip goes into a drag's URI list only if it is a single web address | `linux/src/main.rs`, `linux/src/drag.rs` | Linux clippy |
| macOS: command socket reads at most 256 bytes; `open --`; oversized TIFF refused before conversion; the hold timer keeps an `Arc` instead of a raw address (tests no longer leave dangling pointers) | `macos/src/commands.rs`, `main.rs`, `pasteboard.rs`, `keyboard.rs` | macOS clippy and tests |
| Windows: `uxtheme.dll` loaded from System32 only | `windows/src/tray.rs` | Windows clippy |
| Android release builds strip `Log.v`/`Log.d` (info lines stay: they name steps only) | `android/app/proguard-rules.pro` | release build |

Already handled before this round: `toggle_history` uses `refresh_history` (0.9.1); private rows reach both history UIs as kind `text`, so no link preview was requested for them.

Left for the owner (handoff "decisions"): git history rewrite; the Windows administrator mode redesign (signed Program Files install with `uiAccess`); a link preview setting; asking before adding devices introduced by a paired device; Share behaviour; GPU renderer; a pipelined sync v3. Not done because they need checks on real devices: pairing rendezvous decoupled from the code (and `FCP?` rate limits), pairing code rotation, GNOME extension caller checks, the image BLOB table split and thumbnail cache, keeping valid PNGs without re-encoding, off-UI-thread file and image work, Windows administrator-mode paths, LAN beacon opt-out, Android main-thread, Edge panel size and Compose work.

### 0.9.2 (Android APK replaced 2026-12-02, same version): one-time codes on Android 17

| Change | Where | Verified |
|---|---|---|
| One-time code reader hardened after a review of common OTP pitfalls: keywords match whole words ("pin" no longer matches "shipping"), "promo/zip/coupon/tracking code" don't count, numbers are skipped when they are amounts (currency symbol or code next to them), dates/times/decimals (joined to other digits by `/ . , :`), phone numbers (next to other numeric groups, after `+`, unequal dash halves like 555-1234), masked card endings (`****1234`, "ending in"), or follow "order/ref/account/invoice…"; years only win when nothing else fits; a web-OTP last line (`@example.com #123456`) is trusted first | `core/src/otp.rs` | 20 new cases in the `otp.rs` tests |
| A verification code was copied twice: the notification route read "735190 284613 is your Acme…" (sender short code first) and took 735190. `one_time_code` now collects every candidate and, when there are several, picks the one nearest a keyword word (first on a tie); the notification route also skips the event's first text entry (the title/sender) | `core/src/otp.rs`, `OtpReceiver.kt` (`fromNotification`) | New cases in `otp.rs` tests; on the phone (see PR) |
| Codes sent as RCS chats (Google's verification codes come as verified RCS business messages) never arrive as SMS. `CaptureService` now passes new-message notifications from the default SMS app (or Google/Samsung Messages if the default can't be read) to `OtpReceiver`, which reads the code from the event's visible text: on the Fold7 the accessibility event carries the text but not the Notification object (`parcelableData` is null), which is why the earlier notification attempt never fired. A `<queries>` SENDTO smsto entry lets the app see the default SMS app. A code arriving by SMS and notification is copied once (10-minute window). Notification text is never stored or logged | `OtpReceiver.kt` (`fromNotification`), `CaptureService.kt`, `AndroidManifest.xml` | Fold7, Android 17: a Google RCS code was copied 1.5 s after arrival (`one-time codes: copied (notification)`, one clipboard write) |
| Android 17 holds back `SMS_RECEIVED` for texts with a one-time code for about three hours from apps targeting SDK 37 (compat change 437043173 `FILTER_GENERIC_OTP`; exempt: default SMS app and a few others), so Copy one-time codes never fired on the owner's Z Fold7. The app now targets SDK 36 (compileSdk stays 37), which turns that filter off for it. The receiver ignores texts older than 10 minutes, so a held-back broadcast can't copy an expired code, and logs each step (step names only, never the text or the code). Tried and dropped: reading the code from the SMS app's notification through `CaptureService`; on the Fold7 it never received the code | `android/app/build.gradle.kts` (`targetSdk`), `OtpReceiver.kt` | On the owner's Z Fold7 (Android 17): before, `FILTER_GENERIC_OTP` applied and the receiver never ran; after, a real verification text was copied 0.47 s after arrival (`one-time codes: copied` log, RECEIVE_SMS and WRITE_CLIPBOARD appops) |

### 0.9.2: notification sound picker, smooth Linux slide

| Change | Where | Verified |
|---|---|---|
| Settings › Notification sound: seven sounds generated in code (Low duet default, Pop, Wood tap, Bubble, Felt bell, Whisper tick, Classic chime). Tapping a row picks it and plays it. Stored as a preference, normalized to the default when unknown. `Platform::play_chime()` became `play_sound(id, preview)`. New `Screen.sounds`, `RowAction.radio` and `RadioDot` in the shared UI | `core/src/sound.rs`, `desktop/src/{app,lib,screens,snapshot}.rs`, `featherclip.slint`, `{linux,macos,windows}/src/main.rs`, `{macos,windows}/src/files.rs`, Android `engine.rs`, `Sound.kt`, `Screens.kt` | Sound tests in `sound.rs`; snapshots of the new screen; played on each platform |
| Linux history slide at the display's refresh rate: the app moved its X11 window every 16 ms through Xwayland, which judders on a 120 Hz panel. Now the window goes straight to its final place and the GNOME Shell extension (version 12, new `SlideDock(open, duration)`) eases the window actor's `translation_y` with the same 190 ms cubic easing, clipped at the screen edge. Turning around mid-slide continues from where it is. Without the new extension (older version, or before re-login) the old window move is used | `linux/gnome-extension/extension.js`, `linux/src/gnome.rs` (`slide_dock`), `linux/src/desktop.rs` (`shell_slide`) | Owner tested on the Book4 Edge (120 Hz) after re-login; clippy and Linux tests |
| Linux self-restart (pointer size) exec'd `/proc/self/exe`, so the process showed as `exe`. It now execs the installed path | `linux/src/cursor.rs` (`restart_binary`) | Laptop: `ps` shows `featherclip` |
| Linux pointer watcher compares once right after subscribing, and runs even when nothing was chosen at start-up | `linux/src/cursor.rs` (`watch`) | See 0.9.1 |
| Build scripts: `tools/build-windows.sh x64`, `build/release.sh amd64` with its own `featherclip-build-amd64` image, `package-deb.sh` finds the amd64 binary under its target folder | `tools/`, `build/run.sh`, `linux/package-deb.sh` | x64 packages built |
| Documentation for a rebuild from scratch: new `ARCHITECTURE.md`; `DESIGN.md` rewritten value by value from the Slint file, `screens.rs` and the Compose UI; `START-HERE.md`, `BUILDING.md`, `PROMPT.md` updated. UI preview renders at the real default size (720×720) with current sample settings, plus Notification sound and Change log; `docs/design/screens` regenerated | `*.md`, `tools/ui-preview/src/main.rs`, `docs/design/screens/` | Every DESIGN.md value checked against the code; renders inspected |

### 0.9.1: fixes from the 0.9.0 audit review

Privacy, sync and battery fixes from an audit of 0.9.0. The sync protocol and wire format are unchanged, so 0.7.x and 0.8.x peers keep syncing. No change to the look: no colour, spacing or animation was touched; the one layout fix lets rows with long descriptions grow to fit them.

| Change | Where | Verified |
|---|---|---|
| Settings rows with a long description (Security, Libraries) stayed at their 72 px minimum and the wrapped text ran over the next rows (reported on Windows, same on every desktop). The description now sits in a box as tall as the text at the column's width, and the row's minimum height follows its content | `desktop/ui/featherclip.slint` (`SettingsCard`) | Snapshots of Security and Libraries at 660, 680, 980 and 1400 px wide (`desktop/src/snapshot.rs`); `build/preview.sh` renders byte-identical to before |
| Linux pointer too small after login (reported on the Book4 Edge with Xwayland scale automatic): FeatherClip read the X resources before gnome-settings-daemon published the scaled `Xcursor.size`, and the watcher, started later, missed that one change. The watcher now compares once right after it subscribes, and also runs when nothing was chosen at start-up | `linux/src/cursor.rs` (`watch`) | Laptop: restarted FeatherClip reads `XCURSOR_SIZE=48` (`Xcursor.size` 48, Xft.dpi 215); Linux tests in `build/release.sh` |
| Deleting or expiring private text that never left this device writes a local tombstone and no change entry: the fingerprint (an unkeyed BLAKE3 of the text, from which a one-time code is easy to recover) no longer reaches peers. `private_clips.local` is now 0 (syncs), 1 (never left this device) or 2 (received from a peer: its deletion still syncs). Tombstones sent by 0.9.0 can't be recalled | `core/src/sync.rs` (`delete_clip`, `received_private`, `keep_local_private`) | `local_private_text_leaves_only_a_local_tombstone`; existing sync tests |
| Private text stays out of the search index when edited and when text already in the history is copied again as private; at open, private rows indexed by 0.9.0 are blanked (the `history_updated` trigger updates FTS) | `core/src/history.rs` (`edit`, `write`, `Store::open`) | `private_text_never_reaches_the_search_index` |
| History order index `history_order(favorite DESC, saved_at DESC, id DESC)`: a history page reads only its own rows instead of sorting the whole table (which read every image BLOB) | `history.rs Store::open` | `history_page_uses_the_order_index` (no TEMP B-TREE) |
| Search, filters, paging, changes received from peers, finished transfers and OCR results refresh the view without waking every sync worker (`refresh_history`); local changes still do (`update_history`) | `desktop/src/app.rs` | desktop tests; on the Mac |
| An interrupted receive (timeout, clock check) still refreshes the UI, forwards to other peers, wakes the file worker and removes deleted files: `receive` fills an `Applied` the caller owns and handles on `Ok` and `Err` | `sync.rs receive`, `devices.rs` (`sync2`) | sync tests |
| Sync reads a clip's body, search text and image only after the peer answers `full` (re-read by uid; a clip edited in between is rejected by fingerprint and resent by its own change entry, a deleted one is dropped and its deletion follows) | `sync.rs` (`outgoing`, `payload`, `push`) | sync tests |
| Internet endpoint: once no internet connection has worked for an hour, failed retries no longer keep it up; it then starts at most once per probe interval (5 min) for 60 s. Successful connections renew the 15-minute hold as before | `devices.rs` (`want_internet`, `record`) | sync tests; not measured on hardware |
| Beacon loop: with no paired device it sleeps up to 5 minutes (a joining device's search still wakes the socket) | `devices.rs` beacon loop | pairing tests |
| Loopback bridge: the local client connects first and the bridge accepts only that socket, so another local process can't take the stream | `relay.rs local_bridge` | builds; internet test is `--ignored` |
| HTTP: a body shorter than its Content-Length is refused (TLS close without close_notify is still accepted) | `core/src/http.rs` | builds |
| Desktop private expiry: one single-shot timer at min(next expiry, 60 s), rearmed on every change (Slint's clock pauses during sleep), plus a check when the history window opens; the 5 s repeating timer is gone | `desktop/src/app.rs` | on the Mac |
| macOS: the Dock icon follows the main window from its focus events (plus a re-check 300 ms later) instead of a 300 ms poll | `macos/src/appkit.rs follow_main_window`, `main.rs watch_theme` | on the Mac (open, close button, ⌘W) |
| Windows: private text is written with `CanIncludeInClipboardHistory=0` and `CanUploadToCloudClipboard=0`, and expired private text is cleared from the clipboard (`clear_private_text`) | `windows/src/clipboard.rs` (`write`, `clear_if_holding`), `main.rs` | Windows clippy; on the laptop |
| Windows: clipboard sizes are checked with `GlobalSize` before anything is copied; DIB width × height is checked with `checked_mul` before allocating | `windows/src/clipboard.rs` (`data`, `dib_to_rgba`) | unit tests |
| Windows: the title-bar colour is applied after the main window's own events (focus, show, theme, clicks and keys) instead of a 250 ms poll | `windows/src/main.rs watch_theme` | on the laptop |
| Windows "Work over administrator windows": the elevated step copies FeatherClip to `%ProgramFiles%\FeatherClip` and the task starts that copy, never the user-writable per-user install. The script runs with `-EncodedCommand` and reads the source path from `HKCU\Software\FeatherClip\UserExe` (no path in the script). At start, if the copy differs from the user's (size and time), FeatherClip runs without admin rights and asks once to refresh it. Turning the switch off removes the task and the copy; the uninstaller does too (`--remove-admin`, one approval). Sign-in keeps starting the user's copy | `windows/src/admin.rs`, `main.rs`, `login.rs`, `installer.nsi` | on the laptop |
| Android: private expiry is checked again when the screen turns on, on unlock and when the app resumes (the Handler timer pauses in Doze) | `PrivateClips.kt`, `FeatherApp.kt`, `MainActivity.kt` | built |
| Android: link previews are cached by clip id and fingerprint, so an edited link gets a new preview | `ui/History.kt rememberPreview`, `ui/AppState.kt linkImage`, `native/android/src/engine.rs` | built |
| Android: images are decoded and re-encoded outside the engine lock | `engine.rs put` | built |
| Android: image tiles start from the cached thumbnail (no blank frame when scrolled back) and grid items have a `contentType` | `ui/History.kt`, `ui/AppState.kt cachedImage` | built |
| Android OCR: the English download is only marked done when it worked | `Ocr.kt` | built |

Left for the owner (from the review): Windows does not keep password-manager copies as private text (Linux and macOS do); 0.8.x peers drop the private flag when Sync private text is on (update every device first); the keyboard-hook interval, pairing discovery, shadow animation, dock frame interval, Android downsampling and `animateItem` stay as they are. Measure first: debounced/off-thread history queries, Tesseract reuse, a desktop thumbnail LRU.

### 0.9.0: Windows on Arm64 port

Same approach as the macOS port: the Windows binary compiles the shared `featherclip.slint` and `featherclip-desktop`; only the OS layer is new (`native/windows`, crate `featherclip-windows`, binary `FeatherClip.exe`). Cross-compiled on the Mac (`tools/cargo-windows.sh`, `tools/build-windows.sh`).

| Change | Where | Verified |
|---|---|---|
| Core builds on Windows: owner-only file modes go through `private_fs` (0600/0700 on Unix, no-ops on Windows where `%APPDATA%` is already private to the user); `O_NOFOLLOW` becomes `FILE_FLAG_OPEN_REPARSE_POINT`; data and storage-pointer folder `%APPDATA%\FeatherClip`; screenshot names in local time (`SystemTimeToTzSpecificLocalTime`) | `core/src/private_fs.rs`, `history.rs`, `storage.rs`, `sync.rs`, `devices.rs`, `ocr_languages.rs`, `desktop/src/app.rs open_image` | core tests on macOS and Linux unchanged; Windows clippy |
| `FEATHERCLIP_SNAPSHOTS` moved from the macOS crate into `featherclip-desktop` (`snapshot.rs`) so every desktop shares it | `desktop/src/snapshot.rs` | macOS clippy |
| Clipboard: `AddClipboardFormatListener` on a message-only window (event driven, no polling). Reads text, "HTML Format" (fragment only), PNG, CF_DIBV5/CF_DIB (24/32-bit). Skips offers marked `ExcludeClipboardContentFromMonitorProcessing`, `Clipboard Viewer Ignore`, `CanIncludeInClipboardHistory = 0` (password managers) and copied files (CF_HDROP, `FileGroupDescriptorW`). Quiet writes carry those markers, so neither FeatherClip, other managers nor Win+V history record them | `windows/src/clipboard.rs` | unit tests (DIB round trip, HTML fragment) |
| Shortcut: a low-level keyboard hook (no permission needed). Default: Win+V opens the history (like Super+V on Linux; the hook swallows it, so Windows' own clipboard history stays shut, and a dummy key keeps the Start menu shut after the swallowed Win+key; key repeats are swallowed too). The history opens when V is let go while Win is still held, and Win alone still opens Start. Explorer's own Win+V is turned off (`HKCU\…\Explorer\Advanced\DisabledHotkeys` "V") while Win+V is FeatherClip's, so repeated presses never reach Windows' history; the uninstaller (`--restore-win-v`) gives it back. Settings › Shortcuts: "Use Win+V for FeatherClip" switch; any other key shortcut can be set. The hook is reinstalled every 5 s. Hold Ctrl+V was removed on Windows (owner decision) | `windows/src/keyboard.rs`, `shortcut.rs`, `win.rs set_explorer_win_v` | unit tests; injected keys on the laptop |
| History focus: the history takes the foreground with an empty `SendInput` nudge plus `AttachThreadInput`, retried for 3 s until Windows hands it over; a 100 ms watch closes the history once another app comes to the front (a click outside), and Esc then reaches the window | `windows/src/dock.rs` (`start_watch`), `win.rs force_foreground` | not yet on hardware |
| Drag out: OLE `DoDragDrop` run right after the Slint event (the loop is modal): text as `CF_UNICODETEXT` in a shell data object, images as a PNG in a 10-minute `view-` folder of the viewer cache, files through the shell item's own data object; the card is the drag image (`IDragSourceHelper`) | `windows/src/drag.rs` | not yet on hardware |
| Tray icon: the top-bar mark, white on a dark taskbar (resource 2) and near-black on a light one (resource 3), swapped on `WM_SETTINGCHANGE` "ImmersiveColorSet" | `windows/src/tray.rs`, `build.rs`, `tools/icons/render-icons.js --windows` | not yet on hardware |
| Paste: remembers the foreground window when the history opens, gives it the focus back and sends Ctrl+V with `SendInput` | `windows/src/main.rs paste`, `keyboard.rs post_control_v` | not yet on hardware |
| History window: borderless, topmost, no taskbar button, full width of the monitor with the pointer and over the taskbar (300 px high by default), resized when it moves to a monitor with another scale; a window subclass keeps Windows from painting a frame or title bar (`WM_STYLECHANGING`, `WM_NCACTIVATE`, `WM_NCPAINT`); slides by moving the window, with a window region that rounds the top corners (28 px) | `windows/src/dock.rs` | on the laptop (Dell and laptop screens) |
| Main window: standard frame whose title bar takes the content colour and FeatherClip's own light/dark theme (DWM caption colour), so it blends in as in the mockup | `windows/src/win.rs style_frame` | not yet on hardware |
| Tray icon (Shell_NotifyIcon): left click opens or closes the history, right click shows Open / Clipboard History / Quit (dark menu in dark mode); comes back after Explorer restarts. The same hidden window serves single instance (`WM_COPYDATA` "OpenMain" / "ToggleHistory" / "Ping", window name per data folder) and quits cleanly on `WM_CLOSE` (installer) | `windows/src/tray.rs` | not yet on hardware |
| Launch at sign-in: `HKCU\…\Run\FeatherClip` = `"<exe>" --background` | `windows/src/login.rs` | not yet on hardware |
| Add file and folder choice: `IFileOpenDialog`; open files with `ShellExecuteW`; viewer copies in `%LOCALAPPDATA%\FeatherClip\Cache\open`; chime with `PlaySoundW`, skipped while `SHQueryUserNotificationState` says busy / quiet time / presentation | `windows/src/files.rs` | not yet on hardware |
| OCR: `Windows.Media.Ocr`, offline; a language is available when its Windows language pack has OCR; Download opens Settings › Language & region | `windows/src/ocr.rs` | not yet on hardware |
| Work over administrator windows (Settings › Shortcuts, off by default): Windows hides keys from a non-admin app while an elevated window is in front (UIPI). The switch registers the task "FeatherClip (administrator)" (highest run level, no trigger) after one admin approval; FeatherClip then restarts through it (`--background-admin`), and later non-admin starts hand over to the task. Turning it off deletes the task; the uninstaller deletes it too | `windows/src/admin.rs`, `main.rs set_admin`, `installer.nsi` | on the laptop: Win+V works over an admin PowerShell |
| Symbols: Slint does not fall back from the bundled font, so each symbol is drawn in the first Windows font that has it (GDI glyph check over Segoe UI, Segoe UI Symbol, Cambria Math, Segoe UI Historic); symbols no font has are left out | `windows/src/fonts.rs` | on the laptop |
| Resources: icon (`FeatherClip.ico`, rendered by `render-icons.js --windows`), manifest (per-monitor DPI v2, no elevation), version info; compiled with `llvm-rc` in `build.rs`. Static C runtime (no VC++ redistributable). Per-user NSIS installer (`installer.nsi`: `%LOCALAPPDATA%\Programs\FeatherClip`, Start menu, optional start at sign-in, uninstaller in Settings › Apps) and a portable zip | `windows/build.rs`, `installer.nsi`, `tools/build-windows.sh` | built; PE checked (Arm64, no VCRUNTIME import) |
| About › Libraries lists macOS and Windows groups | `tools/libraries.py`, `native/libraries.json` | regenerated |

### 0.8.0: new pairing and fixes from the owner's list

Pairing is not compatible with 0.7.x: a 0.7.x device cannot pair with 0.8 (its QR link says `v=3`; 0.8 says so and asks to update). Devices already paired keep syncing; the sync protocol is unchanged.

| Change | Where | Verified |
|---|---|---|
| Pairing shows an 8-character Crockford code (40 bits, `ABCD-1234`) and a QR link `featherclip:pair?v=4&c=CODE&a=…&p=…`, both valid 30 s (`CODE_LIFETIME`); after that a refresh button on the QR code asks for a new code (`Request::NewCode`), which also stops the old one | `core/src/devices.rs` (`Hub::new_code`, `pair_link`, `parse_pair_link`, `canonical_code`, `typed_code`), `desktop/ui/featherclip.slint` (Pairing screen), Android `ui/Pairing.kt` | core tests; headless renders; emulator |
| Joining by code: the joining device asks the local network who shows a code (UDP on the beacon port: `FCP?` + 4 bytes of BLAKE3 over the first 3 characters; the showing device answers `FCP!` + the same hash + its port) and tries every answer; if none answers and Sync over the internet is on, it dials an iroh endpoint whose key is derived from the code (`relay::pairing_secret`, ALPN `featherclip/pair/4`) | `devices.rs` (`join`, `discover`, `discovery_query`, `discovery_reply`), `relay.rs` (`start_pairing`, `dial_pairing`) | `finds_the_device_showing_a_code_on_the_network`; real join from a Mac node to the Android emulator over the internet |
| After SPAKE2 + Noise XXpsk0 succeed, the showing device asks "Allow <name> to connect?" (`Event::AskAllow`) and waits up to 60 s (`ALLOW_WAIT`); only on Allow does it register the device and reply. The joining device waits for that reply (`Channel::wait_for_data`) | `devices.rs` (`welcome`, `finish_join`), `peer_transport.rs` | test answers after 4 s; real test answered after 35 s |
| No more typing an IP address (owner, 2026-11-30): the Join screens take only the code. `Request::JoinAddress` stays in the core for tests and `examples/node.rs` (`joinat`) | `desktop/src/app.rs join_device`, Android `ui/Pairing.kt` | core tests (`JoinAddress`) |
| Pairing endpoint closes 5 s after pairing ends, so the last reply over the internet arrives; the reply is sent before pairing closes | `Hub::close_pairing`, `welcome` | found in the real test (the joiner failed before this) |
| Holding Delete/Backspace removes clip after clip, skipping pinned ones | `featherclip.slint` (`handle-navigation`, `unpinned-from`), `app.rs` | `holding_delete_removes_clip_after_clip_but_not_pinned_ones` |
| Emoji and symbol names on hover (0.4 s) | `featherclip.slint` (`Characters`), `characters.rs display_name` | `hover_shows_the_character_name`, render |
| Add file takes several files (one clip each) | `desktop/src/app.rs add_picked`, `macos/src/files.rs`, `linux/src/clipboard.rs`, Android `Main.kt` | builds; Linux portal and zenity paths |
| Linux: dropping an image into a file manager offers only the file (no image/png), so Nautilus keeps "Screenshot <date> <time>.png" instead of "Pasted image.png". Needs the new extension method `TargetApp` (loads after re-login) | `linux/gnome-extension/extension.js`, `linux/src/gnome.rs` (`is_file_manager`), `drag.rs`, `clipboard.rs` | `file_manager_tests`; cause read from Nautilus `paste_files` |
| Linux, Ctrl+V in Files: while FeatherClip owns a copied image, the GNOME extension reports (a direct call to FeatherClip, not a broadcast) whether a file manager is in front (`WatchFocus`, `FileManagerFocused`); FeatherClip then re-offers the image as the named file only, and with PNG again when focus leaves. Re-offers are not recorded again. File-manager list shared in `gnome-extension/file-managers.txt`; extension version 11 | `linux/src/clipboard.rs` (`ImageOffers`), `drag.rs`, `gnome.rs watch_focus`, `desktop.rs` (`file_manager_focused`), `extension.js` | Linux clippy and tests; needs a re-login on the laptop to try |
| Android: the history slides right with the menu (owner's choice) | Android `Main.kt CoverLayout` | emulator |

Security notes on the new pairing:

- The network search reveals 15 bits of the code (hash of 3 characters) to the local network for 30 s. An attacker who hears it still faces 25 bits online, 20 attempts before pairing closes, and the person's Allow.
- The internet endpoint key is derived from the code. Its id is only findable by someone who already knows (or brute-forces offline) the code; 2^40 derivations do not fit in 30 s, and reaching the endpoint still needs SPAKE2 and the Allow.
- The code never crosses the network in the clear: SPAKE2 is unchanged.

### 0.8.0: macOS port, steps 5 and 6 (OCR, files, sound, app bundle, drag-out)

Step 4 needed no code: the owner confirmed that pairing and sync between the Mac and the other devices work.

| Change | Where | Verified |
|---|---|---|
| History window keyboard zones (START-HERE §4 item 2): the 500 ms `edit-arrows` timer is gone. Search zone (`in-search`, entered by typing, a click on the field, Up or Shift+Tab): Left/Right are the field's own, Up/Home/End move the caret on every platform (Shift selects). Clips zone (Down or Tab, or a click on a clip): Left/Right move between clips (Ctrl/Shift keep their marking meaning), Home/End jump to the first and last (End loads more), Up returns to the search with the caret at the end. Return pastes and Escape keeps its layered order. | `desktop/ui/featherclip.slint` (`handle-navigation`, `enter-search`), `desktop/src/keyboard_tests.rs` | Headless test through the real UI with key events (Mac and Linux); clippy |
| OCR with Apple Vision (`VNRecognizeTextRequest`, accurate level, language correction), offline; the shared languages map to Vision names (eng en-US, por pt-BR, spa es-ES, fra fr-FR, rus ru-RU, chi_sim zh-Hans), all available, so no download buttons show. | `macos/src/ocr.rs` | A copied screenshot was recognized automatically |
| + › Add file and Settings › Files › folder: `NSOpenPanel` run on the main queue (`dispatch2`) from the worker thread. | `macos/src/files.rs` | |
| Sync chime with `afplay`. macOS gives apps no Do Not Disturb status, so the sound plays whenever the setting is on. | `macos/src/files.rs` | |
| Drag a card into another app with `NSDraggingSession`: text as a string, images as a PNG named like the clip in a private 0700 "view-" folder (0600, removed after ten minutes or at start), files as their file. The drag image is the card (`card_snapshot`, moved from Linux `desktop.rs` to the shared `dock.rs`). The history window closes after a drop. | `macos/src/drag.rs`, `desktop/src/dock.rs`, `linux/src/desktop.rs` | Simulated mouse drags into a Finder window made a text clipping and the PNG |
| App icon: `render-icons.js --macos` renders `assets/icon/featherclip.svg` (unchanged) on Apple's 824/1024 grid at 16 to 1024 px and packs `native/macos/FeatherClip.icns` with `iconutil`. `CHROMIUM=<path>` lets the script use an existing Chromium. | `tools/icons/render-icons.js`, `native/macos/FeatherClip.icns` | Icon checked visually |
| `tools/build-macos.sh`: locked release build for `aarch64-apple-darwin`, `FeatherClip.app` (bundle id `app.featherclip`, `LSUIElement`, `LSMinimumSystemVersion` 14.0, local network usage text, icon, Liberation Sans licence), signed with the self-signed "FeatherClip Dev" identity (hardened runtime), and `native/dist/FeatherClip-<version>-macos-arm64.dmg` (APFS, with an Applications link). No Developer ID or notarization (owner's Apple account). Deviation from `MACOS.md`: Liberation Sans stays compiled into the binary rather than loaded from `Resources/fonts`. | `tools/build-macos.sh` | `codesign --verify --strict` and `hdiutil verify` pass |
| Menu bar icon: a left click opens or closes the history, a right click (or Control-click) shows the menu (owner's request). The click first takes the focus from the history, which closes it, so a click within 500 ms of that close keeps it closed. | `macos/src/status.rs`, `macos/src/dock.rs` `open_or_just_closed` | Simulated left and right clicks on the installed app |
| Fixed a crash (`RefCell already mutably borrowed`) when the history opened from the menu bar: the dock state borrow is released before the window is shown and focused, since that delivers window events at once. | `macos/src/dock.rs` `set_open` | Same test, no crash |
| Smoother history slide without the black bar (owner's report): the history window is transparent, and instead of Slint redrawing the full-width window at every frame (software renderer, about 10240 by 700 pixels at Retina scale) the window itself moves, a step every 8 ms (ease-out up, ease-in down, 190 ms); `reveal` stays at 1 on macOS. Slint creates the native window a moment after `show`, so the slide waits for it. If another display lies below the screen, the window fades instead. The window keeps 4 points on screen at the start (AppKit drops the focus of a window entirely off screen), and the search field takes the keyboard when the window gains the focus, so Escape and typing work from the first opening. A first attempt with Core Animation (`NSAnimationContext`) did not move the window and was replaced. | `macos/src/dock.rs`, `macos/src/appkit.rs` `slid_out_frame` | Window positions sampled during the slide (for example 1376, 1257, 1229, 1158 … 1086); open, Escape and menu bar toggles on the installed app |
| History window corners were black (owner's report): the software renderer's surface is opaque, so the window is made non-opaque with a clear background and its layer-backed content view is clipped to 28 pt top corners (`cornerRadius`, `maskedCorners`, `masksToBounds`), matching the card. | `macos/src/appkit.rs` `make_panel`, `macos/Cargo.toml` (`NSColor`) | Needs the owner's eyes (no screen capture yet) |
| Emoji and symbol pickers (owner's requests, shared with Linux): the grid fills the window on a regular screen and takes the middle third on an ultrawide one (window wider than 3000 px), centered; the search field now searches the open picker by name (CLDR names and shortcodes from the `emojis` crate, Unicode names from `unicode_names2`, every word must match) and Return inserts the first match, Escape clears the search first; symbol groups ordered Math, Fractions, Arrows, Units, then punctuation, calculus, sets and Greek; a "Most recent" first row per picker (up to 64 kept in the `recent-emoji` / `recent-symbols` values), switchable in Settings › Search window › "Show most recent emoji and symbols" (`character-recents`, on by default). | `desktop/src/characters.rs`, `desktop/ui/featherclip.slint`, `desktop/src/app.rs`, `desktop/src/screens.rs`, `desktop/Cargo.toml`, `macos/src/snapshot.rs` (emoji and symbol snapshots) | Unit tests (search, recent row), snapshots, Linux clippy and tests |
| History window, owner's requests (shared with Linux): a "Files" entry in the type filter (filter 5, `Kind::File`; menu 232 px tall); no circle behind the brand mark; "Copy text" on an image copies the text the automatic pass found, and when there is none reads the image again more thoroughly (`Platform::recognize_text_thorough`: images under 2000 px enlarged twice; Vision with `minimumTextHeight` 0 and language detection; Tesseract with `--psm 11`) and keeps the result for search (`set_ocr_text`). | `desktop/ui/featherclip.slint`, `desktop/src/app.rs`, `desktop/src/lib.rs`, `macos/src/ocr.rs`, `macos/src/main.rs`, `linux/src/ocr.rs`, `linux/src/main.rs`, `macos/Cargo.toml` (text drawing features for the OCR test) | Vision test (ignored by default, about 25 s) reads normal and 7 pt text; Linux clippy and tests |
| Symbol picker gaps on macOS (owner's report): the software renderer draws a glyph with one font and Liberation Sans lacks about 140 of the symbols, which showed as blank cells. `Platform::symbol_font` (default "" on Linux, where fontconfig falls back per character) picks for each symbol the first of Helvetica Neue, Apple Symbols, STIX Two Math, Arial Unicode MS and Menlo that has it (Core Text glyph lookup), else Core Text's fallback if it is a visible font; symbols no font has are left out. `CharacterRow` gained `fonts`. The grid stays centered with rows aligned left. | `macos/src/fonts.rs`, `macos/src/main.rs`, `macos/Cargo.toml` (`objc2-core-text`), `desktop/src/characters.rs`, `desktop/src/lib.rs`, `desktop/src/app.rs`, `desktop/ui/featherclip.slint` | Snapshot of the symbol picker shows every symbol; unit test |
| App icon on macOS 26 framed in a gray square, sidebar logo soft (owner's report): new Icon Composer file `native/macos/FeatherClip.icon` (automatic blue gradient fill plus the white glyph from `desktop/ui/icons/brand.svg`; `assets/icon` untouched) compiled by `build-macos.sh` with Xcode's `actool` into `Assets.car` and `FeatherClip.icns`, `CFBundleIconName` added; without Xcode the prebuilt .icns is used. The sidebar logo is drawn by Slint (gradient squircle plus the glyph) instead of the detailed icon at 28 px (shared with Linux). | `native/macos/FeatherClip.icon`, `tools/build-macos.sh`, `desktop/ui/featherclip.slint` | `NSWorkspace` icon for the installed app shows the full icon; sidebar snapshot. Linux checks not rerun after this change |
| Menu-bar app: regular activation policy (Dock icon, app menu) while the main window shows, accessory when it hides. | `macos/src/appkit.rs` `follow_main_window` | |

### 0.8.0: macOS port, step 3 (clipboard, paste, shortcuts, menu bar, login)

| Change | Where | Verified |
|---|---|---|
| Pasteboard watcher: `changeCount` read every 0.5 s (backing off to 2 s; at once when the history window opens). Records plain text, else HTML (visible text), else PNG or TIFF (converted with `NSBitmapImageRep`). Skips offers marked `org.nspasteboard.ConcealedType`, `TransientType` or `AutoGeneratedType`, and copied files (`public.file-url`). FeatherClip's quiet writes (cut, received clips, paste without recording) carry `TransientType`, so neither FeatherClip nor other clipboard managers record them. Deviation from `MACOS.md`: 0.5–2 s instead of the Linux 0.9–4 s, since reading `changeCount` costs nothing. | `macos/src/pasteboard.rs` | Text, link and PNG copies recorded (checked in the database); poll schedule test |
| Copy, cut and paste: paste writes the pasteboard, closes the history window, activates the app that was in front when it opened (`NSWorkspace.frontmostApplication`), then presses ⌘V with `CGEventPost`. Without Accessibility it copies and says "Copied to clipboard. Press ⌘V to paste." | `macos/src/main.rs`, `dock.rs` | Owner to try on the Mac |
| Shortcuts through one event tap (Accessibility): holding ⌘V longer than the hold time opens the history window, a shorter ⌘V is replayed on key-up so it still pastes (owner decision); the optional key shortcut from the capture dialog is matched by ANSI key code. Settings › Shortcuts: "Hold ⌘V to open" (on by default) and "Hold time" (300–1000 ms, step 50, default 500). FeatherClip's own synthetic keys carry a marker so the tap lets them through. Deviation from `MACOS.md`: no `global-hotkey` crate, since the tap is needed for the hold anyway. | `macos/src/keyboard.rs`, `shortcut.rs` | Tap decisions unit-tested (quick tap pastes, hold opens, key-up swallowed, switch off, key shortcut); owner to try |
| Plain ⌘V can no longer be saved as the key shortcut (it made a quick ⌘V open the history instead of pasting, found by the owner); a ⌘V saved earlier is ignored, and the dialog points to "Hold ⌘V to open". | `macos/src/shortcut.rs`, `main.rs set_shortcut` | Simulated key presses: a 0.1 s ⌘V leaves the window closed, a 0.8 s hold opens it; unit test |
| Holding ⌘V through remote input (RustDesk sends repeats without the autorepeat flag, found in the owner's key log) restarted the hold on every repeat, so it opened only sometimes. A ⌘V key-down within 750 ms of the previous one, with no key-up between, now counts as a repeat. `FEATHERCLIP_DEBUG=1` logs tap decisions, the hold timer and history-window events to stderr. | `macos/src/keyboard.rs`, `main.rs debug!` | Unit test; simulated remote-style holds (key-downs every 30 ms) open the window |
| Shortcut capture on macOS: Slint reports ⌘ as "control" and ⌃ as "meta"; ⌥ letters and digits typed as other characters (⌥V = √) are mapped back to their key. | `macos/src/shortcut.rs` | Unit test |
| Settings › Automatic paste switch on macOS: shows whether Accessibility is granted, asks macOS for it or opens Privacy & Security › Accessibility; the row follows changes made there. macOS also asks once at start while hold ⌘V is on and access is missing. | `macos/src/main.rs`, `keyboard.rs` | |
| Shared: `Platform::PASTE_ACCESS_LABEL`, `shortcut_rows`, `shortcut_summary` (Settings shows "Hold ⌘V" when no key shortcut is set) and `preference_changed`; the switch key is now `paste-access`; `screens::toggle`, `number` and `BLUE` are public for platform rows. Linux keeps its rows and labels. | `desktop/src/lib.rs`, `screens.rs`, `app.rs`, `linux/src/main.rs` | Linux clippy and tests |
| Single instance: Unix socket (0600) in the per-user temporary folder, named after the data folder; commands `OpenMain`, `ToggleHistory`, `Ping`. A later launch hands over its request and exits. Deviation from `MACOS.md`: the temporary folder instead of the data folder, because socket paths are limited to 104 bytes. | `macos/src/commands.rs` | `--toggle-history` from a second launch opened the history window and exited |
| Menu bar icon: own `NSStatusItem` with the top-bar icon as an 18 pt template image and the menu Open FeatherClip, Clipboard History, Quit FeatherClip. Slint's `SystemTrayIcon` on macOS draws the image untinted (white on a light menu bar) and shows its title as text, so it stays hidden here (`native_tray`). | `macos/src/status.rs` | |
| Launch at login with `SMAppService.mainAppService`. | `macos/src/login.rs` | |

### 0.8.0: macOS port, step 2 (both windows open)

A new `native/macos` crate (`featherclip-macos`) runs the shared desktop app on macOS. Only the windows work so far; clipboard, paste, shortcut, menu bar, launch at login, file chooser, OCR and chime report "Not available on macOS yet" until steps 3 to 5.

| Change | Where | Verified |
|---|---|---|
| `struct MacOs` implements `Platform`: device name from `scutil --get ComputerName`, system name from `sw_vers`, "macOS · Apple silicon", theme from winit `ThemeChanged` plus a check once the window exists, `open` for files, viewer copies in `~/Library/Caches/FeatherClip/open`. | `macos/src/main.rs` | Devices page shows the Mac's name and "macOS · Apple silicon" |
| Main window: transparent title bar, full-size content, hidden title, so the traffic lights sit on the sidebar (`DESIGN.md` §6). History window: borderless, not resizable, always on top, no shadow; full width at the bottom of the screen with the pointer, joins all Spaces and full-screen apps, stays out of ⌘Tab; same 190 ms reveal as Linux; closes on focus loss, Escape and the close button. | `macos/src/dock.rs`, `macos/src/appkit.rs` | Both windows open on the Mac Studio; AppKit-to-winit coordinate test |
| Scrolling, pointer tracking and search clicks of the history window moved from Linux into the shared `dock::HistoryInput`, so both platforms use the same code. | `desktop/src/dock.rs`, `linux/src/desktop.rs` | Scroll tests moved with it (desktop 4 tests) |
| Liberation Sans (1.07.4, GPLv2 with font exception, `desktop/fonts/LICENSE.txt`) bundled and registered at start, so text has the Linux metrics. | `desktop/fonts/`, `macos/src/main.rs register_fonts` | Text in the screenshots is Liberation Sans |
| Shortcut type for macOS: key plus ⌘⌃⌥⇧, labels like "⌥⌘V". Unset by default; the hold-⌘V default comes in step 3. | `macos/src/shortcut.rs` | Unit test |
| Data in `~/Library/Application Support/FeatherClip` on macOS (XDG folders elsewhere, unchanged). | `core/src/history.rs`, `core/src/storage.rs` | Linux tests unchanged |
| Sidebar logo drawn from `icons/featherclip.svg` (the unchanged copy of `assets/icon/featherclip.svg`) instead of the 512 px PNG, which the renderer shrank to 28 px with jagged edges; crisp at any display scale, Linux included. | `desktop/ui/featherclip.slint` (sidebar `Image`) | Owner noticed the low-resolution logo on the Mac; snapshot before/after in `build/step2/compare/logo.png` |
| Development aid: `FEATHERCLIP_SNAPSHOTS=<folder>` renders the main screens and the history window in light and dark to PNGs at the sizes of `docs/design/screens`, then quits (no Screen Recording permission needed). | `macos/src/snapshot.rs` | 14 PNGs; compared side by side with `docs/design/screens` in `build/step2/compare/` |

Visual check: layout, colours, icons, spacing and sizes match the references in light and dark. Differences come from the data (empty history, no paired devices, shortcut "Not set", launch at login off) and from the font: the references were rendered on the Mac without Liberation Sans, so a few lines wrap differently. Not yet checked on screen: the traffic lights over the sidebar and the history window's rounded top corners (needs Screen Recording).

### 0.8.0: macOS port, step 1 (shared desktop crate)

No behaviour change. The platform-neutral half of the Linux app moved into a new crate so the macOS app can reuse it instead of copying `main.rs` (`MACOS.md` §2, step 1).

| Change | Where | Verified |
|---|---|---|
| New workspace crate `featherclip-desktop`: compiles `featherclip.slint` (moved with its icons and `emoji.slint` from `native/linux/ui/`), and holds `screens.rs`, `characters.rs`, `previews.rs` (moved unchanged apart from paths) and `app.rs` (the `App` struct, its methods and start-up, moved from Linux `main.rs`). | `native/desktop/`, `native/Cargo.toml` members | Clippy `-D warnings --all-targets` clean (Linux container) |
| `Platform` trait for what each OS provides: clipboard copy/cut/paste and paste permission, history window (create, toggle, close, drag), shortcut, single-instance commands, tray, launch at login, theme, file chooser, open file, viewer folder, chime, OCR engine. `Shortcut` trait for the stored/captured binding. `EventMessage` is now generic over the shortcut type; `WaylandPasteAccess` is renamed `PasteAccess`. | `desktop/src/lib.rs` | Linux implements every method by delegating to its existing modules |
| `screens::groups` takes a `PlatformRows` (system name, launch at login, shortcut label, paste switch, libraries group) instead of reading `autostart` and `shortcuts` itself. | `desktop/src/screens.rs` | Same rows as before |
| Image helpers (`decode_image`, `image_clip`, `image_from_file`) moved from `clipboard.rs` to `desktop/src/images.rs`; scroll-sensitivity constants and `SHORTCUT_PREFERENCE` to `desktop/src/lib.rs`. | `linux/src/clipboard.rs`, `desktop.rs`, `shortcuts.rs` | |
| Linux `main.rs` (2,314 → about 420 lines) now holds `struct Linux` (implements `Platform`), the pointer-size restart hook and the command line; `HistoryDock::new()` still picks the Slint backend before any window exists. | `linux/src/main.rs` | Tests: Linux 13 + desktop 1 (the characters test moved) + core 27 passed, 2 ignored, as before |
| Paths updated: `.deb` icons, preview tool, icon/mockup/emoji generators, release test command (`-p featherclip-desktop`). `tools/libraries.py` lists the desktop crate's dependencies under "Linux app" (not rerun; `libraries.json` unchanged). | `linux/package-deb.sh`, `tools/`, `build/` | Preview renders byte-identical to the baseline (17 PNGs); `.deb` built with `build/release.sh arm64` |

### 0.7.2 (fixes from two external reviews)

Two independent reviews of the 0.7.1 bundle were assessed against the source. One supplied a revised source tree, which was merged after review; the rest was implemented here. Deliberately not taken: porting anything from CrossPaste (owner rule), the share confirmation dialog (owner decision: shares add straight away), and the reviewer's build script (it dropped the owner's environment script and the `~/Downloads` APK copy).

| Change | Where | Origin |
|---|---|---|
| One bounded image decoder for every path: 48 MiB decoder budget and raster, pixel count checked from the header before decoding; fingerprinting falls back to hashing the bytes | `history.rs decode_clip_image`, `engine.rs to_png`, `clipboard.rs`, Android `Ocr.kt` | Both reviews (N1); test `refuses_images_whose_header_claims_too_many_pixels` |
| Android shares: SEND only, MIME checked, image read only via a read grant from the sender (not FeatherClip's own media permission), I/O off the UI thread, **no confirmation** | `ShareActivity.kt`, `Images.hasReadGrant` | Review 2, dialog removed here; verified on the emulator: share from Gallery added, ungranted URI refused |
| Unique FileProvider path per Open image; provider roots narrowed to `Download/` and `Documents/` plus cache folders | `ui/Main.kt`, `file_paths.xml` | Review 2 (S7, S8) |
| Image picker uses API-31 calls (crashed on Android 12) and validates "Always" without rendering icons | `ImageApps.kt` | Review 2 |
| Bounded staging copy when adding files | `Images.copyLimited`, `ui/Main.kt` | Both (N7) |
| Beacon: nonce cached only after the MAC verifies; no 200 ms wakeup loop without paired keys | `devices.rs run_beacon` | Both (N2) + review 2 |
| Beacon source address is only a hint, tried on the next connection and stored after a Noise handshake there succeeds; port taken from the paired identity | `devices.rs beacon_hints`, `Hub::connect` | Review 1 (N3), implemented here |
| Relay: 16 concurrent sessions, 6 bridged streams, handshake timeout, allow-list rechecked per stream | `relay.rs` | Both (N4, S2) |
| Relay start no longer holds `internet` (blocked `via_relay` on the listener for up to 5 s) | `devices.rs want_internet` | Review 1 (N4), implemented here |
| Pairing: failed attempt makes the next wait 2 s (not holding the window busy); closes after 20 failures instead of 3 (each attempt has a fresh 6-character code) | `devices.rs show_code`, `MAX_FAILED_CODES`, `FAILED_CODE_PAUSE` | Review 1 (N5), implemented here; existing pairing test runs with 3 / 50 ms under `cfg(test)` |
| Cleanup selection, pin check, delete and tombstones in one transaction | `storage.rs` | Both (S9); test `cleanup_keeps_file_deletions_local_and_pins_intact` |
| Received/imported files published with no-overwrite and retry; partial files 0600 in 0700 folders with `O_NOFOLLOW` | `files.rs publish`, `sync.rs fetch_file` | Review 2 (N6); collision test |
| Peer clock more than a day ahead is refused without acknowledgment | `sync.rs` | Review 2 |
| HTTP: one deadline across redirects; library check HTTPS-only to its three hosts | `http.rs`, `about.rs` | Both (N8, S11) |
| Hub shutdown wakes UDP and hello workers and waits briefly for the sockets | `devices.rs Devices::stop` | Review 2 |
| `connect_any` skips attempts not yet started once one address answers | `devices.rs` | Review 1 |
| Desktop: online-status timer only while Devices shows; pointer check only after the watcher reports a change; restart prefers the installed binary after an upgrade | `main.rs` (`TIMERS`, `watch_peers`), `cursor.rs` | Review 1 (S10), implemented here |
| Linux viewer copies expire while running and are swept at start | `main.rs` | Review 2 (S6) |
| Desktop history window: brand mark in a tonal circle matching the + and Settings buttons | `featherclip.slint` | Owner request |
| Removed: 11 unused icons, stray `libiroh*.so` (and `build-android.sh` now copies only `libfeatherclip.so`), unused `ACCESS_WIFI_STATE` / `WAKE_LOCK`, BootReceiver no longer exported, unused export function | various | Both |

Not done, by design or pending a decision: native Wayland clipboard observation (GNOME 51 offers no data-control protocol; checked on the owner's laptop), at-rest encryption, first-run privacy choices, lazy payload loading, keyboard navigation work, stable iroh id (S1).

### 0.7.1

| Change | Where | Verified |
|---|---|---|
| New icons from the two SVGs, unmodified. Linux: window, sidebar, pixmap, hicolor scalable and 512 px icons, and the GNOME top-bar tray (white mark). Android: launcher (adaptive: the full artwork scaled so the launcher mask cuts inside its blue rim, on a matching gradient background), themed (monochrome) icon, in-app logo, and status-bar notification icon (vector conversion of the top-bar SVG). | `tools/icons/render-icons.js`, `native/linux/ui/icons/`, `android/app/src/main/res/` | Emulator launcher and About; `.deb` installs `/usr/share/icons/hicolor/scalable/apps/featherclip.svg` |
| About starts with a description of the app. | `about.rs DESCRIPTION`, `screens.rs`, `Screens.kt AboutPage`, `engine.rs` op `about` | Emulator |
| "Remove cleaned-up clips on other devices" (default off). Automatic cleanup and Clear unpinned turn into synced deletes (tombstone plus change log). File clips stay local-only. | `storage.rs remove()`, `history.rs remove_ids`, `engine.rs`, `screens.rs`, `Screens.kt StoragePage` | Unit test `cleanup_deletes_everywhere_only_when_chosen`; emulator UI |
| Updates page and update checks removed (installs come from stores and package managers). | `featherclip.slint`, `main.rs`, `Main.kt` | Builds; emulator drawer |
| Android: Import/Export removed from Storage, and the JNI `import` / `export` ops removed. The Linux CLI `--import` remains. | `Screens.kt`, `engine.rs` | Emulator |
| Android: own image-app picker with Just once / Always. "Always" stores a `ComponentName` in private SharedPreferences (`featherclip-ui` / `image-app`), and it is used only while that component still resolves `ACTION_VIEW image/png`. Settings › Open images with shows the choice; tapping it resets to Ask every time. `<queries>` added for `ACTION_VIEW image/*`. | `ImageApps.kt`, `Main.kt openImage`, `AppState.kt imageChoice`, `Screens.kt`, Manifest | Emulator: picker shown, Always opened Gallery directly the next time, reset worked |
| Desktop: emoji and symbol pickers virtualized. Rust lays out rows per (picker, columns) once and caches them; a `ListView` creates only the visible rows. Before, the panel built 1,180 Rectangle + Text + TouchArea trees each time it opened, all drawn by the software renderer. | `characters.rs`, `featherclip.slint Characters`, `Symbols` global | Unit test `wraps_each_group_to_the_columns`. On-device timing not measured: the owner was using the laptop at the time. |
| Desktop: Open image writes to `$XDG_CACHE_HOME/featherclip/open` (default `~/.cache/featherclip/open`; folder 0700, files 0600, copies older than 10 min removed), not `/run/user/1000/featherclip-open`. Loupe's AppArmor profile denies `/run/user/**`, which caused the "Permission denied" error. | `main.rs open_image` | AppArmor denial found in the journal; the new path is allowed by the profile (`owner @{HOME}/.cache/**`) |
| Desktop: pointer shrinking. At login, FeatherClip waits up to 4 s for gnome-settings-daemon to publish `Xcursor.size` / `Xft.dpi`, instead of falling back to the logical Wayland size. A watcher thread follows root `RESOURCE_MANAGER` changes. If the desktop's pointer no longer matches the one loaded at start, the app re-execs `/proc/self/exe --background` the next time none of its windows is visible and no file chooser is open. | `cursor.rs`, `main.rs` (cursor timer, `App::any_window_visible`) | Builds and lints. The root cause is inferred (libXcursor and winit read the size once); the trigger was not reproduced. |
| Clippy clean-ups for the newer toolchain (no behaviour change). | `devices.rs`, `peer_transport.rs`, `history.rs`, `examples/node.rs`, `screens.rs` | Tests |

### 0.7.0 (previous round, same session)

- Sync addresses: all of a device's addresses are exchanged in the hello and tried in parallel (`connect_any`).
- Internet sync through iroh (`relay.rs`), on by default (Settings › Sync over the internet).
- Online and offline status from real answers.
- Library update check in About › Libraries.
- No sound while Do Not Disturb is on.
- Colour-only emoji set (`tools/emoji.py`).
- Desktop Open image and drag names.
- Android: grid layout, Open image, clear the system clipboard on delete, no multicast lock (`CHANGE_NETWORK_STATE` added).

## 5. Threat model

**Assets:**

- Clipboard history: may hold passwords, tokens and personal data.
- Device private keys (pairing and sync identity).
- The list of paired devices and their addresses.

**Trust boundaries:**

1. **Network attacker (LAN or internet):**
   - Can reach the TCP listener (all interfaces), the UDP beacon port, and the iroh endpoint while it runs.
   - Must not read or alter clips, impersonate a device, or exhaust the app.
2. **n0 relays and the address lookup (`dns.iroh.link`):** they are honest-but-curious infrastructure. They see endpoint ids, IP addresses and timing, never plaintext. Noise IK runs end-to-end inside QUIC, keyed by device keys pinned at pairing.
3. **Paired devices:** they are fully trusted for clip content, and a compromised paired device can add, alter or delete clips everywhere. The new cleanup-everywhere option gives no paired device any new power: synced deletes already existed.
4. **Other apps on the same device:**
   - Android: sandboxing applies. Exposed surfaces are the exported MainActivity, ShareActivity (SEND text and images), the CaptureService (guarded by `BIND_ACCESSIBILITY_SERVICE`), BootReceiver, and per-URI FileProvider grants.
   - Linux: same-user processes are trusted by the OS model (they can read `~/.local/share/featherclip` anyway).
5. **Remote web content:** link previews and library-check responses are untrusted input (size and time limited, address checked).

**Network endpoints contacted:**

| Endpoint | When | What is sent |
|---|---|---|
| Paired devices' addresses (TCP 24940, UDP beacon) | Sync | Noise-encrypted records; the beacon carries only MAC tags |
| `use1-1`, `usw1-1`, `euc1-1`, `aps1-1` `.relay.n0.iroh.link` | Only while a paired device is out of direct reach and Sync over the internet is on | QUIC carrying the Noise channel; iroh endpoint id |
| `dns.iroh.link` (pkarr) | Same | Publishes this endpoint's home relay URL under its endpoint id; looks up peers |
| Any public URL in a copied link | Link previews | Plain GET, generic User-Agent "FeatherClip Link Preview" |
| `crates.io`, `repo1.maven.org`, `dl.google.com` | Only when the user presses About › Libraries › Check | Library names; User-Agent "FeatherClip (library update check)" |
| `raw.githubusercontent.com/tesseract-ocr/tessdata_fast/<commit>` | First OCR in a language | Download, SHA-256 pinned |

## 6. Security review of this round

Severity is the author's estimate. Items marked **Open** were not changed; they are owner decisions or follow-ups.

| # | Severity | Area | Finding | Status |
|---|---|---|---|---|
| S1 | Medium (privacy) | `relay.rs` | The iroh endpoint id is derived deterministically from the device key (`blake3::derive_key("FeatherClip 3 internet endpoint key", …)`). It is stable forever, and it is published to `dns.iroh.link` together with the home relay. n0 (or anyone watching the lookup service) can link the device across networks and see when it is online. The relays also see both peers' IPs. | **Open.** Options: rotate the iroh key (for example per day, derived with a date and announced in the hello), self-host a relay and DNS, or keep the internet route off by default. |
| S2 | Low | `devices.rs` listener | Connections bridged from the relay share 127.0.0.1 and get `Ticket::unlimited`, bypassing the 3-per-address limit. Only ids on the allow-list (paired devices) get through iroh, so only a paired device can use this to fill the 6 workers and the queue of 16. | Accepted; a paired device is trusted (boundary 3). |
| S3 | Low | `devices.rs` `via_relay` | Exemption is decided by the exact source `SocketAddr` of sockets the bridge itself bound (`Relay::carries`). Another local process cannot claim an address the bridge holds. Without relay it gets ordinary per-address admission and must still pass Noise IK. The blanket loopback exemption exists only under `cfg(test)`. | Verified |
| S4 | Low | `relay.rs` allow-list | Incoming iroh connections are checked against `allowed(remote_id)` before any stream is accepted. The iroh id is not bound to the Noise static key, so paired device A could present B's traffic. Noise IK still authenticates the actual device key afterwards, so this grants nothing beyond being paired. | Verified |
| S5 | Info | `devices.rs` hello | Hello messages are capped at `MAX_HELLO_BYTES = 4096`, at most `MAX_ADDRESSES = 8` addresses, and names at 32 characters. Learned addresses come only from authenticated peers; loopback and unspecified addresses are dropped. A paired device can still point others at arbitrary addresses, which yields only failed Noise handshakes to third parties: small, rate-limited connection attempts. | Verified |
| S6 | Low (privacy) | Linux `open_image` | Image copies in `~/.cache/featherclip/open` (0700/0600) are removed only when the next image is opened (older than 10 min), so the last opened image stays on disk until then. The previous location under `/run/user` was tmpfs, cleared at logout. | **Open.** Could also clean at start-up and quit. |
| S7 | Info | Android FileProvider | `file_paths.xml` includes `<external-path name="storage" path="."/>`, the whole shared storage. The provider is not exported, and URIs are granted one at a time to the app opening the file, so no other app gains access by itself. The broad root only matters if a bug let attacker-controlled paths reach `getUriForFile`; today the paths come from files FeatherClip saved. | **Open.** Narrow it to the configured save folder. |
| S8 | Info | Android `ImageApps` | The picker lists `MATCH_DEFAULT_ONLY` activities for `ACTION_VIEW image/png` and excludes FeatherClip itself. "Always" is re-validated before every launch. The intent carries only `FLAG_GRANT_READ_URI_PERMISSION` for a single 0600 cache file under `cache/open/`, deleted after a few minutes. | Verified |
| S9 | Info | `storage.rs` cleanup-everywhere | Off by default. When on, the device's cleanup becomes a synced delete for non-file clips: pinned clips stay excluded, as in local cleanup, and file clips are never deleted remotely. The deletion happens on the other devices even if they are configured to keep more. That is the documented meaning of the switch. | Verified by test |
| S10 | Info | `cursor.rs` restart | `exec` of `/proc/self/exe --background` keeps the PID. File descriptors opened by Rust std carry `CLOEXEC`, so sockets, D-Bus connections and the SQLite handle close; SQLite WAL keeps the database consistent. If the package was upgraded meanwhile, `/proc/self/exe` still runs the old (deleted) binary until the next normal start. There is no shell, and no environment input reaches the command line. | Verified by reading; not exercised live |
| S11 | Info | Library check | It only runs on a button press, over rustls to fixed hosts, with a generic User-Agent; responses are size-limited and parsed as JSON or XML. The owner's request was to remove the update option for the app itself; this library check is separate and is still available. | Owner may want it removed too |
| S13 | Info | Linux `open_image` name | The file name comes from a synced clip (`Clip::image_file_name`). It is used only if `files::valid_name` accepts it (no `/`, `\`, NUL or control characters; not `.` or `..`); otherwise a generated screenshot name is used. The extension is always `.png`. No path traversal out of the `open` folder. | Verified by reading |
| S12 | Info | Android exported components | ShareActivity accepts SEND `text/plain` and `image/*` from any app, by design: the user starts sharing. CaptureService requires the system-only `BIND_ACCESSIBILITY_SERVICE`. BootReceiver only starts the service. | Unchanged |

Carried over from earlier audits, still owner decisions:

- No at-rest encryption of history.
- Clips from password managers are recorded unless the source app marks them sensitive.
- Link previews fetch copied URLs from the user's IP.
- Received clips are placed on the clipboard.

## 7. Where to look first

1. `relay.rs` and `devices.rs` (search for `via_relay`, `Admission`, `exchange_hellos`, `learn_address`): the network-facing code added in 0.7.0.
2. `peer_transport.rs`: handshake patterns, the SPAKE2 PSK, and record and time limits.
3. `storage.rs remove()` together with `history.rs remove_where`: the new synced-delete path.
4. `cursor.rs watch` / `restart`: a new thread and a new exec path.
5. `ImageApps.kt` and `Main.kt openImage`: URI grants and the stored component.
6. `native/desktop/src/app.rs open_image`: temp file permissions and the name sanitising for clip-provided file names.
