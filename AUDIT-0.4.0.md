# FeatherClip 0.4.0 — audit, hardening and redesign

Scope: the 0.3.9 audit bundle (Rust/Slint app, GNOME Shell extension, packaging scripts). The bundle's checksums matched `SHA256SUMS`. Findings come from static review of all security-relevant source plus tests run on Linux ARM64 (Ubuntu 22.04 container, rustc 1.100). Nothing here was tested on a real GNOME 51 session.

## Summary

No critical or high-severity issues. The 0.3.9 code was already careful: Noise-encrypted sync with a 128-bit pairing secret, SSRF-safe link previews, hash-pinned OCR models, strict size limits, parameterised SQL and literal FTS queries. `cargo audit` reported no vulnerabilities before or after (the same 7 "unmaintained" notices, all transitive via Slint/winit/accesskit). The bundle had no secrets or personal data.

## Findings

| # | Severity | Where | Issue | Status |
|---|---|---|---|---|
| 1 | Medium | `peer_transport.rs` | Timeouts were per read, so a peer sending one byte every few seconds could hold one of the 4 connection workers indefinitely, blocking all sync. The listener is on all interfaces, and this was reachable before any authentication. | Fixed: hard wall-clock deadlines (10 s handshake, 120 s authenticated transfer); test added |
| 2 | Medium (privacy) | `devices.rs` | With default settings, UDP discovery probes were answered from any source address, disclosing device name and public key off-LAN and allowing small reflection amplification. | Fixed: only directly attached subnets get an answer |
| 3 | Medium (privacy) | `history.rs` | The database was created with the process umask (0644). Protection relied on the parent directory being 0700, which does not hold for a user-chosen storage directory or older profiles. History is stored unencrypted and may contain passwords. | Fixed: DB, WAL and SHM forced to 0600 on create and open; default directory forced to 0700; test added |
| 4 | Low | `history.rs` | Deleted clips lingered in free database pages. | Fixed: `secure_delete=FAST`, `trusted_schema=OFF` |
| 5 | Low | `link_preview.rs` | curl honours proxy environment variables, which bypasses the validated, address-pinned destination (the proxy resolves the name itself). | Fixed: `--noproxy '*'`, `--max-redirs 0`, `--tlsv1.2` |
| 6 | Info | build | No LTO or overflow checks; build-machine paths (`/workspace/...`) embedded in the binary; package built with default maintainer and file times. | Fixed: LTO, one codegen unit, overflow checks, reproducible `.deb`. Path remapping removed the `/workspace` and build-directory paths; about 120 generic Rust standard-library and crate paths remain (no user or machine names) |

Verified as sound: pairing code expiry and single-device reuse, Noise IK/XXpsk0 usage and static-key pinning, clip validation on every insert and import, redirect handling and private-range filtering in link previews, OCR model download pinning, shortcut and autostart quoting, extension caller check and lock-screen/overview guards. The binary is PIE with full RELRO and BIND_NOW.

## Not changed — your call

- **Password managers.** Clips copied from password managers are recorded like any other. Honouring the `x-kde-passwordManagerHint` target (and offering at-rest encryption or auto-expiry) would close the biggest remaining privacy gap.
- **Link previews are on by default**, so every copied URL (including ones with tokens in the query string) is fetched from your IP. Consider making them opt-in.
- **Received clips overwrite the local clipboard by default.** A compromised paired device could swap clipboard contents (for example a payment address). It is by design, but worth knowing.
- **Extension D-Bus caller check** trusts whoever owns `io.github.featherclip.Native`. A same-user process that claims the name while the app is closed could drive paste. Same-user code already has this power, so it is low risk.
- **Sync is sequential.** One unreachable paired device costs up to 3 s per clip before the next device is tried.
- **Seven unmaintained transitive crates** (`bincode`, `chrono`, `pin-utils`, `ttf-parser`, `zbus_names`, `zvariant`, `zvariant_derive`) come from Slint's own dependencies and cannot be removed here.
- `reference/repository-AGENTS.md` (workspace release notes with `/workspace` paths) was left out of the cleaned tree.

## Dependencies

Every dependency is at its newest release; there are no newer pre-releases of any of them. Slint 1.19.0 is the newest Slint.

Upgraded across a major version: zbus 5→6 (async-only, so a small `bus.rs` wraps it), ashpd 0.13→0.14, scraper 0.25→0.29, sha2 0.10→0.11, x11rb 0.13→0.14, qrcode 0.14→0.15, if-addrs 0.14→0.15. All other crates moved to their newest compatible versions through the lockfile.

Held back on purpose: `fontique` stays at 0.12, because the copy Slint 1.19 uses is 0.12 and the direct dependency exists only to switch it to dlopen fontconfig. `cargo deny` (policy in `deny.toml`) passes.

## Redesign

Neutral light/dark palette, hairline borders, flat surfaces, one accent colour used only for focus and selection, black/white primary buttons. Changes:

- Sidebar: wordmark and quiet navigation, no colour fills.
- Settings: flat grouped lists, monochrome icons, custom switch, slider and segmented control instead of stock widgets.
- Devices: single-line cards, one primary action.
- History dock: neutral cards with type and age as plain metadata; the selected card gets a 2 px accent border; calmer search field and menus.
- Dialogs shrink to their content.

Every property and callback is unchanged, so the Rust side did not need UI changes. Rendered previews of each screen, light and dark, are produced by `build/preview.sh`.

## Verification

- `cargo test --release`: 12 tests pass (9 original, 3 new: trickle deadline, full read, database permissions). The pairing and sync test passes with the new transport.
- `--check-db` passes (SQLite 3.54.1, FTS5).
- The real release binary launches under Xvfb and shows the new interface.
- Not done: install and run on GNOME 51 hardware, drag-to-paste, the Wayland portal path, and the amd64 package.

## Rebuilding

```sh
build/release.sh arm64      # build, test, package (Docker); amd64 runs under emulation
build/preview.sh            # render UI previews to build/preview/
```
