# FeatherClip

A clipboard history that syncs between your own devices, end-to-end encrypted, with no
server and no account. It runs on Windows, macOS, Linux and Android, and it's tiny: native
Rust with no Electron, no web view and no Java runtime on the desktop.

![History window](docs/screenshots/history-light.png)

## Highlights

- **Very lightweight.** On Windows, Task Manager shows about 3 MB while FeatherClip waits
  in the tray. A 24 MB app on macOS, a 32 MB binary on Linux.
- **Every kind of clip.** Text, links with previews, images and files. Pin, search and
  filter by kind; the text in images is recognized, so screenshots are searchable too.
- **Opens where you work.** Win+V on Windows, Super+V on Linux, hold ⌘V on macOS, or the
  tray / top-bar icon. Pick a clip and it's pasted into the app you were in. Drag clips
  out into other apps. Or hold Ctrl (⌘ on a Mac) and press the number a clip shows.
- **Pinned clips are safe.** Deleting or cutting one asks first.
- **Syncs with no server.** Pair two devices by typing an 8-character code or scanning a QR
  code. Pair A with B and later B with C, and A and C find each other too. On the same
  network devices talk directly; elsewhere they connect peer to peer over the internet.
- **Careful with passwords.** Text that password managers mark as private is hidden in
  the history, never indexed, kept on this device unless you allow syncing it, and
  removed after 1 minute, 5 minutes, 1 hour, 1 day, or kept, as you choose. Copies made in
  a RustDesk remote session stay on that computer.
- **One-time codes on Android.** Optional: when a text message brings a sign-in code,
  FeatherClip copies just the code and clears it after 10 minutes.
- **Emoji and symbol pickers**, searchable by name, with a "Most recent" row.
- **A soft sound when a clip arrives** from another device, picked from seven in Settings (or off).
- **Light and dark**, and the same interface on every desktop platform.

| | |
|---|---|
| ![Devices](docs/screenshots/devices-light.png) | ![Settings](docs/screenshots/settings-dark.png) |
| ![Join a device](docs/screenshots/join-light.png) | ![Pairing](docs/screenshots/pairing-dark.png) |
| ![Appearance](docs/screenshots/appearance-light.png) | ![Text recognition](docs/screenshots/ocr-dark.png) |

![History window, dark](docs/screenshots/history-dark.png)

On Windows: Win+V opens the history over whatever you were doing, and the tray icon follows the taskbar's light or dark theme.

![FeatherClip on Windows](docs/screenshots/windows-history.png)

![Tray icon on Windows](docs/screenshots/windows-tray.png)

## Why it's different

**Light on memory.** FeatherClip is native Rust with a Slint interface, drawn by its own
small software renderer. Measured on real machines in daily use:

| Platform | Memory | How it was measured |
|---|---|---|
| Windows 11 on Arm (Snapdragon X Elite) | 3.2 MB in Task Manager (private working set), 20 MB working set with shared system libraries | Task Manager and `Get-Process`, idle in the tray |
| macOS (Apple silicon) | 38 MB resident, 79 MB footprint | `ps` and `footprint`, after 90 minutes |
| Linux (GNOME, arm64) | 60 MB private, 100 MB resident | `/proc/<pid>/status`, 30 minutes after start |

The emoji and symbol pickers only draw the rows on screen, and large images are refused
before decoding (about 12.5 megapixels at most), so a huge paste can't fill memory.

**Easy on the battery.** Nothing polls in a tight loop while you're idle:
- With no paired device there is no network traffic at all.
- Paired devices find each other with a small encrypted beacon every 10 minutes, or
  every minute only while a device is out of reach, and at once when your network changes.
- Once one address answers, the other connection attempts stop.
- Out-of-reach devices are checked every 5 minutes; the internet route shuts down 15
  minutes after it was last needed.
- On the desktop, the online-status timer only runs while the Devices page is open.
- Android needs no wake locks; it runs a small connected-device service.

**Syncs over the internet without a server or an account.** On the same network,
devices talk directly over TCP. When they can't reach each other, the same encrypted
channel is carried over [iroh](https://www.iroh.computer) (QUIC): it tries to punch a
direct connection through both routers first and only falls back to a public relay when
that fails. A relay passes encrypted bytes along. It never sees your clips or keys.
There is no FeatherClip server, no cloud copy of your history, no sign-up and no
telemetry. You can switch the internet route off in Settings.

**Built for security.**
- End-to-end encryption with the Noise protocol (`Noise_IK_25519_ChaChaPoly_BLAKE2s`).
  Each device's key is pinned at pairing, so nobody can slip in later.
- Pairing uses a short one-time code turned into a strong shared key with SPAKE2, so the
  code can't be guessed offline. Codes expire after 30 seconds, failed tries slow down,
  pairing closes after 20 failed attempts, and nothing pairs until you press Allow.
- Strict limits everywhere: handshake and transfer timeouts, connections per address
  and per device, message sizes, and a bounded image decoder on every path.
- Received files never overwrite an existing file, and partial downloads are private.
- Link previews refuse private network addresses, so a link can't probe your router.
  OCR language files are pinned by checksum.
- Outbound requests carry a generic User-Agent and no personal data.
- The code has had three independent security reviews: no critical or high-severity
  issues. Every finding and its status is listed in [`REVIEW.md`](REVIEW.md) §6.
  Still open, and listed there: the internet address of a device is stable, so the
  relay operator could tell when it's online, and the history database on disk is not
  encrypted (it relies on your disk encryption).

## Download

Get the latest build from [Releases](../../releases):

| Platform | File | Needs |
|---|---|---|
| Windows 11 | `FeatherClip-<version>-windows-x64-setup.exe` (Intel/AMD) or `-windows-arm64-setup.exe` (Snapdragon), or the portable `.zip` | Installs per user, no admin rights. Win+V opens the history. To use it over apps running as administrator, turn on Settings › Shortcuts › Work over administrator windows |
| Linux (Ubuntu 22.04 or newer, GNOME) | `featherclip_<version>_amd64.deb` (Intel/AMD) or `_arm64.deb` | `sudo apt install ./featherclip_<version>_amd64.deb` |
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
| `native/linux`, `native/macos`, `native/windows` | The platform layers |
| `android` | Android app (Kotlin, Compose) on top of the core |
| `assets/icon` | Icon artwork |
| `tools`, `build` | Build, packaging and icon scripts |

For working on the code or rebuilding the apps (people and AI assistants alike), read
[`START-HERE.md`](START-HERE.md) (rules, state, open work),
[`ARCHITECTURE.md`](ARCHITECTURE.md) (how every part works, from the database and sync
protocol to each OS layer), [`DESIGN.md`](DESIGN.md) (visual rules),
[`BUILDING.md`](BUILDING.md) (tool versions and build steps) and [`REVIEW.md`](REVIEW.md)
(threat model and every change with how it was verified). [`PROMPT.md`](PROMPT.md) is a
ready-made opening instruction for an AI taking over the project. Release notes: [`native/linux/CHANGELOG.md`](native/linux/CHANGELOG.md).
