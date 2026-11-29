# FeatherClip 0.5: multi-platform plan

Approved mockups: `mockups/` (generator `tools/mockups/render.js`). Base: `src/featherclip-0.4.5-google-m3`.
Order: Android (Galaxy Z Fold 7) first, then macOS (Apple silicon), Windows (Arm64), Linux (Arm64).

## Rules (from Rafael)
- FeatherClip's features only; nothing from CrossPaste. No screen may resemble CrossPaste.
- Android: no Emoji/Symbols; history + type filter + `+` (Add photo / Add file).
- Background clipboard capture on Android; sync everything two-way between all devices.
- No sync options: all types always sync; relay and "write received clips to clipboard" always on.
- Files: only via `+ > Add file`; copy/cut of files elsewhere is never captured. Settings > Files: folder
  (default Downloads/FeatherClip) + per-file limit (max 512 MB). Deleting a file clip deletes the file on all devices.
- Files searchable: name, extension/type, text inside text-based files. PDF/Office: name + type only.
- Latest library versions, betas allowed.

## Workspace (`native/`)
- `core/`: platform-free library. history (SQLite FTS5), storage, legacy, preferences, devices + peer_transport
  (Noise), clipboard_markup, link_preview (Rust HTTP client instead of curl), sync v2, files.
- `linux/`: the 0.4.5 desktop app on top of core.
- `android/`: Rust cdylib (Slint mobile UI, JNI bridge) + Gradle project (Kotlin services).
- later `desktop/` platform layers for macOS and Windows.

## Sync v2 (core)
- Every clip and change gets a 128-bit id; every device keeps a seen-set. Duplicates are dropped and never forwarded.
- Never forward to the sender; hop limit as a safety net.
- Per-peer persistent outbox (always on), parallel per-peer delivery, exponential backoff.
- Catch-up on connect: exchange summaries (ids + fingerprints since last watermark), pull what is missing.
- Operations: add, delete (tombstone), pin/unpin, edit. Newest change wins (hybrid logical clock).
- Fingerprints normalised: text line endings, images by decoded pixels.
- Clipboard echo suppression: fingerprint of what FeatherClip writes is ignored by the watcher, plus a
  private clipboard marker per platform.
- Files: chunked, resumable, encrypted transfer; stored in the chosen folder; size limit enforced on add and receive.

## Android
- Foreground service type connectedDevice, no self-stop timer (CrossPaste stops after 5 h 55 min).
- Capture: Accessibility service reacting only to real copy signals (system "Copied" confirmation, Copy
  buttons, Ctrl+C), then a brief focus window with read retries (150/400 ms). CrossPaste grabs focus on every tap.
- Also: capture on app resume, share-sheet target (text/images/files).
- Received clips written to the clipboard directly (background writes are allowed).
- OCR: Tesseract4Android with the same tessdata packs as Linux.

## Tests
- Core: multi-node loopback tests (4 nodes; mesh and chain): copy once => exactly one clip per node and the
  network goes quiet; offline/online catch-up; delete/pin/edit; CRLF and re-encoded image dedupe; echo simulator;
  files incl. resume and size limit.
- Devices: Fold 7 (adb), Mac, Book4 Edge (ssh), Windows when available.

## Status (2026-11-25)

- Core: sync v2, file sync and file search are done; 20 core tests pass (`cargo test -p featherclip-core`).
- Android 0.5.0 is released: `~/Claude AI/apps/featherclip/FeatherClip-0.5.0-android-arm64.apk`. Build it with `tools/build-android.sh`.
  - Tested on a Fold 7 cover-size emulator (1080×2520 at 420 dpi) and at inner-screen size (1968×2184).
  - Paired with a headless Mac node (`cargo run -p featherclip-core --example node`) over adb reverse/forward. Verified both directions: history, pins, deletes (saved files deleted on both sides), a 3 MB file (checksum matched) and offline catch-up.
  - Background capture works through Accessibility: copy signal → focus window → clipboard read.
  - QR scanning uses ZXing core. ML Kit crashed in R8 release builds because component discovery failed.
- Next: port the Linux crate to the new core, then macOS (Apple silicon), Windows arm64 (gate `std::os::unix`) and Linux arm64 builds.
