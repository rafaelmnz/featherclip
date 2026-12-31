# FeatherClip architecture: how the apps are built

This document explains how FeatherClip works, from the database to each operating-system
layer. It's written so that a developer or another AI can understand, rebuild or
recreate any of the apps from this repository. It describes the code as of 0.9.1. Where
it names a file or symbol, that's where to look.

Related documents: [`START-HERE.md`](START-HERE.md) (rules, state, open work),
[`BUILDING.md`](BUILDING.md) (tool versions and build steps), [`DESIGN.md`](DESIGN.md)
(visual rules), [`REVIEW.md`](REVIEW.md) (threat model, network endpoints, every change
with how it was verified), [`native/linux/CHANGELOG.md`](native/linux/CHANGELOG.md) (user
release notes).

## 1. The product in one page

FeatherClip keeps a searchable history of everything copied (text, links, HTML, images,
files) and syncs it between one person's own devices. There's no account and no
FeatherClip server. Devices pair with a one-time code and then talk directly, end-to-end
encrypted. When no direct path exists, they go through public iroh relays, which only
see encrypted bytes.

| Platform | Shape | History shortcut | Package |
|---|---|---|---|
| Linux (GNOME, Ubuntu 22.04+) | Rust + Slint, windows through XWayland, GNOME Shell extension | Super+V | `.deb` (arm64, amd64) |
| macOS 14+ (Apple silicon) | Rust + Slint, AppKit layer | hold ⌘V (300 ms–1 s) | `.app` in a `.dmg` |
| Windows 11 (Arm64, x64) | Rust + Slint, Win32 layer | Win+V | NSIS per-user installer, portable zip |
| Android 12+ (arm64) | Kotlin + Jetpack Compose over the Rust core (JNI) | app, share sheet, tile | `.apk` |

The three desktop apps compile **the same Slint file** (`native/desktop/ui/featherclip.slint`)
and share all app logic (`native/desktop`). Only a thin OS layer differs. Android has
its own Compose UI that follows the same design and calls the same Rust core.

Main features: history window that slides up from the bottom of the screen, search
(SQLite FTS5), pin, edit, multi-select, drag clips out to other apps, paste into the
previous app, link previews, OCR of images (Tesseract on Linux, Vision on macOS,
Windows OCR, ML Kit on Android), files (sent to paired devices in chunks), private text
(password-manager clips hidden, kept for a set time, not synced unless allowed), Android
SMS one-time codes, emoji and symbol pickers, sync sounds, light and dark themes.

## 2. Repository map

| Path | What it holds |
|---|---|
| `native/Cargo.toml` | Rust workspace: one version for every crate (`[workspace.package] version`) |
| `native/core` | `featherclip-core`: everything that isn't UI or OS-specific |
| `native/desktop` | `featherclip-desktop`: the shared desktop app, the Slint UI, the `Platform` trait |
| `native/linux` | `featherclip` (binary `featherclip`): Linux layer, GNOME extension, `.deb` script, changelog |
| `native/macos` | `featherclip-macos`: macOS layer (AppKit through `objc2`) |
| `native/windows` | `featherclip-windows` (binary `FeatherClip.exe`): Win32 layer (`windows` crate), icon, manifest, `installer.nsi` |
| `native/android` | `featherclip-android`: JNI library (`engine.rs`) loaded by the Android app |
| `android/` | Android app (Gradle, Kotlin, Compose) |
| `assets/icon/` | The owner's icon artwork (SVG). Never edit; render sizes from it |
| `tools/` | Build scripts (`build-macos.sh`, `build-windows.sh`, `cargo-windows.sh`, `build-android.sh`), icon renderer, emoji/library generators, `ui-preview` |
| `build/` | Docker build image and scripts (`check-linux.sh`, `release.sh`, `run.sh`, `preview.sh`), Unicode data, macOS test helpers |
| `docs/` | Screenshots and design renders |

### `native/core/src`

| File | Role |
|---|---|
| `history.rs` | SQLite store: schema and migrations, writes, search, paging, pins, edits, private text, OCR text. `Store` |
| `sync.rs` | Sync v2 (state-based replication), change log, tombstones, file chunks. Tests in `sync_tests.rs` |
| `devices.rs` | The device hub: TCP listener, admission control, pairing window and codes, hello exchange, address learning, beacon loop, internet fallback, worker pool, events to the UI. `Hub`, `Options`, `DEFAULT_PORT = 24940` |
| `peer_transport.rs` | Noise channels. Sync: `Noise_IK_25519_ChaChaPoly_BLAKE2s`. Pairing: `Noise_XXpsk0` with SPAKE2 turning the 8-character code into the PSK. Record and time limits |
| `relay.rs` | iroh endpoint (n0 presets). Accepts only paired iroh ids and bridges each QUIC stream to the local TCP listener (`local_bridge`) |
| `beacon.rs` | Private UDP beacon: a nonce plus tag slots that only paired devices can recognise. Lets devices follow each other's new addresses |
| `protocol.rs` | Wire constants (pairing protocol 3, sync protocol 2, Noise prologue) |
| `files.rs`, `private_fs.rs` | Received files (cleaned names, checksum verified, private partial downloads) |
| `storage.rs` | Cleanup rules: old images, size limit, Clear unpinned, cleanup on every device |
| `link_preview.rs`, `http.rs`, `clipboard_markup.rs` | Link previews over a minimal rustls HTTPS client (public addresses only), HTML handling |
| `ocr_languages.rs` | OCR language packs, downloads pinned by SHA-256 |
| `otp.rs` | One-time code detection (Android SMS) |
| `sound.rs` | Sync and notification sounds, generated in code (no audio files) |
| `about.rs` | About text, Security page text (`SECURITY`), library list, library update check |
| `preferences.rs` | Typed settings in the `preferences` table |

### `native/desktop/src`

| File | Role |
|---|---|
| `lib.rs` | The `Platform` trait each OS implements, events, shortcut types |
| `app.rs` | `App`: all screen behaviour, history window logic, start-up (`run`), timers |
| `screens.rs` | Settings, About, Security, Libraries pages built as rows (`SettingRow`) |
| `dock.rs` | History window geometry shared by the OS layers |
| `previews.rs`, `images.rs` | Link preview and image loading for cards |
| `characters.rs` | Emoji and symbol picker rows (virtualized) |
| `snapshot.rs` | `FEATHERCLIP_SNAPSHOTS=<folder>`: renders every screen to PNG, then quits |
| `keyboard_tests.rs` | History window keyboard navigation tests |
| `../ui/featherclip.slint` | The whole desktop UI. `../ui/emoji.slint` is generated by `tools/emoji.py` |
| `../build.rs` | Compiles the Slint UI and embeds the changelog |

## 3. Data model (SQLite, `history.rs`)

One database per device in the platform data folder (`FEATHERCLIP_DATA_DIR` overrides).
The files are created 0600. `secure_delete` is on.

| Table | Purpose |
|---|---|
| `history` | One row per clip: `uid` (16 bytes, derived from the content, so the same copy on two devices is one clip), `kind` (`text`, `link`, `html`, `image`, `file`), `body`, `search_text` (blank for private text), `image` BLOB, `fingerprint`, `favorite` (pinned), `saved_at`, clocks |
| `history_fts` | FTS5 index over `search_text`, kept in step by triggers |
| `image_ocr_jobs`, `image_ocr_text`, `image_ocr_fts` | OCR queue and recognised text, searchable |
| `preferences` | Settings (key, value) |
| `sync_clock` | This device's node id and hybrid logical clock |
| `changes` | Compacted change log: one entry per clip uid, with a sequence number. Each peer has a cursor |
| `peer_state` | Per-peer cursor (`acked`) and node id |
| `tombstones` | Deleted clips (`uid`, deletion clock, `local`), kept 90 days so deletions reach devices that were offline |
| `file_jobs` | Pending file transfers per peer, with retry backoff |
| `private_clips` | Private text: `expires_at` and `local` (0 = syncs, 1 = never left this device, 2 = received from a peer) |
| `local_clips` | Clips a remote desktop session (RustDesk) brought to this device's clipboard: kept here, never synced, and nothing is sent when they are deleted. They have a random `uid` |

Device identity and pairings (keys, names, addresses, iroh ids) are stored by
`devices.rs` (`State`) next to the history.

## 4. Pairing and sync

**Pairing** (`devices.rs`, `peer_transport.rs`):
1. Device A opens Pairing and shows a QR code plus an 8-character one-time code (30 s,
   one attempt each; wrong codes close pairing). The pairing window closes by itself after 10 minutes.
2. Device B scans or types the code. It finds A on the local network, or through the
   internet path.
3. SPAKE2 turns the code into a shared key, used as the PSK of a `Noise_XXpsk0`
   handshake. The code never crosses the network, and a listener can't test guesses offline.
4. Both sides exchange and pin their long-term X25519 public keys. A asks its user to Allow.
5. Pairing spreads: in each `Hello`, a device introduces its other paired devices, so if
   A pairs with B and B with C, then A and C connect too. A device that was forgotten stays forgotten.

**Connections:** every sync connection is `Noise_IK` with the pinned keys over TCP port
24940 (changeable in Settings, stored as `sync-port`). Unknown keys are refused. Each side sends a `Hello`
(name, addresses, iroh id, introductions). Devices learn each other's addresses from
connections and from the private beacon (UDP), which carries no name or key.

**Internet fallback** (`relay.rs`): when no direct path works, the same Noise channel
runs inside an iroh QUIC stream (hole punching first, then n0's public relays). The iroh
endpoint runs only while a paired device is out of direct reach, and backs off when a
peer has been away for a while (`INTERNET_FAILING`, `INTERNET_TRY_HOLD`). The relays see
endpoint ids, IP addresses and timing, never clips. Settings › Sync turns it off.

**Sync v2** (`sync.rs`): state-based and loop-free. Each change stamps the clip with a
hybrid logical clock (content and pin have separate clocks). A device applies an
incoming state only if it's strictly newer, and forwards only what it applied, so a
state crosses each link at most once. The sender walks the change log from the peer's
cursor and sends a `Header` per clip. The receiver answers `full`, `meta` or `skip`.
Only on `full` does the sender read and send the body, image or file (`payload`). File
contents follow in chunks with a checksum. 0.7.x and 0.8.x peers stay compatible:
any protocol change must keep the wire format.

Private text: kept local unless Settings allows syncing it. A deletion or expiry of
private text that never left the device writes only a local tombstone.

Copies brought by other software (`history.rs` `Source`, set by each OS layer from the
clipboard formats):
- **RustDesk** puts `dyn.com.rustdesk.owner` next to what it copies. On X11 the owner is asked
  for its formats (twice, 650 ms in all); content whose owner doesn't answer is treated as
  RustDesk's, an answer without the mark as an ordinary copy. A new clip goes into
  `local_clips` and stays out of `changes` when it is pinned, edited, pasted, dragged or
  cleaned up. Content that is already in the history is left alone (private text makes it private). The same content copied
  normally (Copy in the clip's menu included), or sent by a peer, makes it an ordinary clip with the shared content-derived `uid`.
  Private text it brought never syncs, whatever "Sync private text" says, and stays private here, with its expiry, when
  it is copied normally or a peer's clip has or gets the same text (a private peer clip brings its own expiry); the
  peer's own clip stays as it is.
- **Universal Clipboard** (`com.apple.is-remote-clipboard`, macOS) is recorded and synced like
  any copy, except when the clip is already there: then it is an echo, and nothing changes.
- On Linux, what the clipboard holds when FeatherClip starts is treated the same way, and the
  same content losing RustDesk's mark is not a new copy: GNOME offers the content of an app
  that quit again without its marks. So another app's copy of the very same content counts as
  one only after another app copied something else in between.

## 5. The desktop app (`native/desktop`)

`App` (in `app.rs`) owns the Slint windows (`FeatherClip` main window, `HistoryWindow`,
drag preview), the `Store` and the `Hub`. It wires every UI callback, and refreshes the
history from the store through `refresh_history` (one page at a time, never the whole table).
`Platform` (in `lib.rs`) is the only thing an OS layer implements:
clipboard read/write (`copy`, `copy_quietly`, `cut`, `clear_private_text`), paste into
the previous app (`paste`, `paste_access`), history window creation and toggling,
drag-out, global shortcut, theme watch, launch at login, OCR, file pickers, sounds
(`play_sound`), device name. To add a platform: implement `Platform`, start it with
`featherclip_desktop::run`, and keep the UI file untouched.

Pasting on macOS and Windows (`paste_wait.rs`): after the history closes, a timer checks every
10 ms whether the app (macOS: process, Windows: the window, its owner or a dialog of it) that was in
front is back, and whether keys that would change the shortcut are still held. 40 ms after both
are true it presses the paste shortcut. After 1 s it gives up: the clip stays on the clipboard
and the status says so, as do a few words next to the menu bar icon (macOS) or a silent notification (Windows). With no known previous app it presses after a fixed 120 ms. On Linux the
X11 path and the GNOME extension make the same checks themselves (up to 1 s and 650 ms).

UI rules that matter when changing `featherclip.slint`:
- Same look on every desktop. Platform differences go through `in property` values with
  the Linux behaviour as default (`DESIGN.md`).
- Settings pages are lists of `SettingRow` rendered by `SettingsCard`. A row's height
  follows its wrapped description (the text sits in a box as tall as its wrapped height).
  Slint doesn't size wrapped text by width inside layouts on its own.
- The history window slide is driven by `reveal` (0 to 1) from the OS layer.

## 6. Linux layer (`native/linux`)

- Windows open through **XWayland** on GNOME (`desktop.rs`), because a Wayland client
  can't place its own window at the bottom of a chosen monitor. The history dock is an
  X11 window sized to the monitor's width.
- **GNOME Shell extension** (`gnome-extension/`, installed by the `.deb` to
  `/usr/share/gnome-shell/extensions/featherclip@featherclip.local`, D-Bus name
  `io.github.featherclip.Gnome`). It does what a Wayland app can't: top-bar icon
  (`SetTrayIcon`), capture the focused window and monitor (`CaptureTarget`), paste into
  it (`Paste`), drag-to-paste (`BeginDrag`, `DragPointer`, `CaptureDropTarget`), file
  manager detection (`WatchFocus`, `TargetApp`), and the history slide (`SlideDock`:
  the Shell eases the window's picture at the display's refresh rate while the window
  stays at its final place). Without the extension, Super+V, history and sync still
  work, paste works into X11 apps, and the tray uses StatusNotifierItem. The app talks
  to the Shell on the session bus as `io.github.featherclip.Native` (`bus.rs`), which also
  makes it single-instance. A new extension version only loads after logging out and in.
- **Clipboard** (`clipboard.rs`): GNOME has no Wayland data-control protocol, so the
  clipboard is watched through XWayland (XFixes) with a backing-off poll as fallback.
- **Shortcut** (`shortcuts.rs`, `gnome.rs`): Super+V is a GNOME custom keybinding that
  runs `featherclip --toggle-history`. GNOME's own Super+V (notifications) is moved aside.
- **Paste** (`paste_input.rs`): X11 targets through XTest. GNOME Wayland targets through
  the extension, with the RemoteDesktop portal as fallback.
- **Pointer** (`cursor.rs`): XWayland windows need the scaled `Xcursor.size` that
  gnome-settings-daemon publishes for X clients, not GNOME's logical size. Read at
  start, watched afterwards, and the app restarts itself in place (when no window is
  showing) if the desktop's value changes.
- OCR: Tesseract (system English model from the package, other packs downloaded).
- Command line: `--background`, `--toggle-history`, `--check-db`, `--search QUERY`, `--import PATH`.

## 7. macOS layer (`native/macos`)

- AppKit through `objc2`. The main window gets traffic lights on the sidebar. The
  history window sits at the bottom of the pointer's screen, on all Spaces (`dock.rs`).
- **Hold ⌘V** (`keyboard.rs`, `shortcut.rs`): one CGEvent tap (needs Accessibility).
  A short ⌘V pastes normally (sent on key-up). Holding past the set time opens the history.
- Clipboard via `NSPasteboard` change count polling (`pasteboard.rs`). Paste by posting ⌘V.
- **Memory while hidden:** two seconds after a window hides, its last picture is dropped
  (`appkit.rs` `release_when_hidden`), and blocks of 256 KB or more are mapped straight from
  the system (`memory.rs`), because macOS's allocator keeps freed ones as the app's memory.
- Activation policy follows the main window (Dock icon only while it's open: `appkit.rs`).
- Menu bar icon (`status.rs`), Vision OCR (`ocr.rs`), launch at login (`login.rs`), single
  instance over a Unix socket (`commands.rs`).
- Signed with a self-signed "FeatherClip Dev" certificate so Accessibility survives
  rebuilds. Developer ID signing and notarization aren't set up.

## 8. Windows layer (`native/windows`)

- Win32 through the `windows` crate. Cross-compiled from macOS (`tools/cargo-windows.sh`).
- **Win+V** (`keyboard.rs`): a low-level keyboard hook catches Win+V. Explorer's own Win+V
  is disabled through the per-user `DisabledHotkeys` value (restored by `--restore-win-v`
  and the uninstaller). A switch in Settings gives Win+V back to Windows.
- History window over the taskbar (`dock.rs`), title bar tinted to the content
  (`win.rs`), tray icon in the top-bar style following the taskbar theme (`tray.rs`).
- **Clipboard** (`clipboard.rs`): clipboard listener. Private text and FeatherClip's own
  quiet copies are written with `ExcludeClipboardContentFromMonitorProcessing`, and
  private text also with `CanIncludeInClipboardHistory=0` and `CanUploadToCloudClipboard=0`.
  Reads are size-checked before copying.
- **Work over administrator windows** (`admin.rs`, off by default): Windows blocks a
  normal app's hook and paste over elevated apps. When turned on, an elevated script
  copies FeatherClip.exe to `%ProgramFiles%\FeatherClip` (writable only by admins) and
  registers the scheduled task "FeatherClip (administrator)" with highest privileges,
  which starts that copy at sign-in. When the per-user exe changes (update), the next
  start asks once to refresh the copy. `--remove-admin` removes both.
- Windows OCR (`ocr.rs`), launch at login (Run key, `login.rs`), single instance.
- Installer: `installer.nsi` (per-user, `%LOCALAPPDATA%\Programs\FeatherClip`, no admin
  rights). Not code-signed, so SmartScreen asks once.

## 9. Android app (`android/`, `native/android`)

- `native/android/src/engine.rs`: JNI entry points over the core (`Store`, `Hub`), used
  by `Native.kt`. Built with cargo-ndk for arm64.
- Kotlin: `FeatherApp` (start-up), `FeatherService` (foreground service for sync),
  `CaptureService` and `Clipboard.kt` (clipboard capture, within Android's limits),
  `ShareActivity` (Share › FeatherClip adds straight away, no confirmation),
  `OtpReceiver` (SMS one-time codes, off by default), `PrivateClips` (expiry, also after
  sleep), `Screenshots`, `Ocr` (ML Kit), `Sound`, `BootReceiver`.
- UI (`ui/`): Compose screens `Main`, `History`, `Pairing`, `Screens` (Settings, Storage,
  About), `ImageApps`, `Theme`. State in `AppState`.
- minSdk 31, targetSdk 36 (37 would make Android 17 hold back one-time-code texts for hours; see `OtpReceiver.kt`), compileSdk 37. Release signing needs the owner's keystore (not in the repo).

## 10. How changes are verified

- Lints and tests: clippy with `-D warnings` and `cargo test` for Linux (in Docker),
  macOS and Windows (`tools/cargo-windows.sh clippy …`). Core sync tests run offline.
- UI: `./build/preview.sh <folder>` renders the real Slint UI headless with sample data.
  Compare against the previous renders: unrelated screens must stay byte-identical.
  `FEATHERCLIP_SNAPSHOTS=<folder> FEATHERCLIP_DATA_DIR=<scratch>` renders every screen from
  the real app on each OS (on Windows, run it in the signed-in session).
- Real devices: each release was installed and checked on a Mac, a Galaxy Book4 Edge
  (Ubuntu and Windows on Arm) and Android. A real pairing test uses
  `native/core/examples/node.rs` against the Android emulator.
- Every change is recorded in `REVIEW.md` §4 with where it lives and how it was checked,
  and user-facing changes go in the changelog.
