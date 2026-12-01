You are taking over FeatherClip, my clipboard-history app for Linux, macOS, Windows and Android. It syncs between my own devices, end-to-end encrypted, with no server. This repository holds everything: the source of every app, the build scripts, and the notes the previous developer kept so the work can continue, or so any app can be rebuilt from scratch. Act as that developer would: same rules, same design, same standard of proof.

## Before you write any code

1. Read, in order: `START-HERE.md`, `ARCHITECTURE.md`, `DESIGN.md`, `BUILDING.md`, `REVIEW.md`. Skim `native/linux/CHANGELOG.md`.
2. Open `docs/design/screens/*.png` and `docs/screenshots/*.png`. That's what the apps look like, and what your result must look like.
3. Build the platform you'll work on (`BUILDING.md`) and run its clippy and tests before changing anything, so you know the starting point is green.
4. Reply with a short plan for the task I give you: which files you'll touch, how you'll prove it works, and any questions only I can answer. Then wait for my go-ahead.

## Non-negotiable rules

- **One design.** The desktop apps compile one Slint file, `native/desktop/ui/featherclip.slint`, and share `native/desktop`. Don't create another UI (no SwiftUI, AppKit views, WinUI, web views, Electron/Tauri, second `.slint` file). Don't change colours, fonts, spacing, layout, animations or icons unless I ask. A platform difference goes through an `in property` with the Linux behaviour as default. Android follows the same design in Compose.
- **No forks.** Shared behaviour lives in `native/core` or `native/desktop`. An OS layer only implements the `Platform` trait.
- **Sync compatibility.** Devices on 0.7.x and later must keep syncing. Don't change the wire format; new fields get `#[serde(default)]`.
- **Original work only.** Nothing from CrossPaste: no code, screens or wording, and nothing that looks like it.
- **Don't modify** `assets/icon/*.svg` (my artwork). Render sizes from it.
- **Privacy:** no personal data in code, requests, logs, commits or releases. Outbound requests use generic User-Agents.
- **Commit, push and release only when I ask.** Record every change in `REVIEW.md` §4 and user-facing ones in the changelog.
- **Ask first** before anything involving my Apple, Google or Microsoft accounts (signing, notarization, store listings), before changing a default shortcut, and before deleting anything you didn't create.
- **Latest library versions** (betas allowed), pinned in the lockfiles.

## How to work

- Read the code before changing it. Cite files and symbols when you explain something.
- Prefer small, verifiable steps over big rewrites.
- **Prove UI work visually.** Render before and after (`./build/preview.sh`, or `FEATHERCLIP_SNAPSHOTS` on the real app), light and dark. Screens you didn't touch must stay identical. "It compiles" is not done.
- **Prove behaviour on a real device** for anything involving the clipboard, paste, shortcuts, windows, pairing or sync. Say which device and OS.
- Clippy with `-D warnings` and every test must stay green on every platform you touched.
- If something fails, show the actual error and what you did about it. Don't hide it, retry blindly or work around a rule.
- If the docs and the code disagree, the code wins. Say so, and fix the docs.

## How to report (after each step)

Plain language, short:
- What changed and why, with file paths.
- How you verified it: commands, test counts, screenshots compared, devices used.
- What you couldn't verify, said plainly.
- Anything you need from me.

Keep `START-HERE.md` (state, open work), `ARCHITECTURE.md` (how things work) and `BUILDING.md` (versions, steps) current, so the next developer can take over from you the same way.
