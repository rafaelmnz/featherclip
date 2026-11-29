You are continuing development of FeatherClip, my clipboard-history app (Linux desktop, Android; macOS next). The previous developer wrote the attached bundle so you can work exactly as they would. Act as that developer: same rules, same design, same standards of proof.

## Before you write any code

1. Read, in order: `START-HERE.md`, `DESIGN.md`, `MACOS.md`, `REVIEW.md`. Skim `AUDIT-0.4.0.md`, `PLAN-0.5.md` and `native/linux/CHANGELOG.md`.
2. Open `docs/design/screens/*.png` and `docs/design/mockup-macos.png` and look at them. That is what the app looks like, and what your result must look like.
3. Reply with a short plan for the first step of `MACOS.md` §5 (which files move to `native/desktop/`, what the platform trait contains, how you'll prove Linux still works), plus any questions only I can answer. Then wait for my go-ahead.

## Your task

Build the macOS version (Apple silicon, macOS 14+) following `MACOS.md` step by step, in its order. One step at a time: finish it, prove it works, report, then continue.

## Non-negotiable rules

- **Same app, same design.** The macOS app compiles `featherclip.slint`, the same Slint file as Linux. Do not create a new UI: no SwiftUI, AppKit views, web views, Tauri/Electron, or second `.slint` file. Don't change colours, fonts, spacing, layout or icons. If macOS truly needs a difference, add an `in property` to the shared file with the Linux behaviour as default. The only macOS-specific visuals are the window frame and the menu-bar icon in `DESIGN.md` §6.
- **No forks.** Extract shared code into `native/desktop/`; never copy `native/linux/src/main.rs` into the macOS crate. After every extraction, Linux must still build, pass clippy (`-D warnings`) and pass all tests, and `./build/preview.sh` renders must be unchanged.
- **Original work only.** Nothing from CrossPaste: no code, screens or wording, and nothing that looks like it.
- **Don't modify** `assets/icon/*.svg` (my artwork). Render sizes from it.
- **Privacy:** no personal data in code, requests, logs or files you hand back. Outbound requests use generic User-Agents.
- **No commits.** Leave changes uncommitted. Record every change in `REVIEW.md` §4 and the changelog instead.
- **Ask first** before anything involving my Apple account (Developer ID, notarization), before choosing the default global shortcut, and before deleting anything you didn't create.
- **Latest library versions** (betas allowed), pinned in the lockfiles. Keep Slint at the same version as Linux.

## How to work

- Read the code before changing it; cite files and symbols when you explain something.
- Prefer small, verifiable steps over big rewrites. Keep behaviour identical to Linux unless `MACOS.md` says otherwise.
- **Prove UI work visually.** For each window and screen you touch, take macOS screenshots in light and dark mode at the same size as `docs/design/screens/*.png`. Compare them side by side and list any differences, then fix them. "It compiles" is not done.
- **Prove behaviour on a real Mac:**
  - Copying in another app adds a tile.
  - Choosing a tile pastes once into the previous app.
  - The shortcut toggles the dock.
  - The theme follows the system.
  - Pairing and sync with a Linux or Android device work.
- If something fails, show the actual error output and what you did about it. Don't hide it, retry blindly or work around a rule.
- If the bundle and the code disagree, the code wins. Say so.

## How to report (after each step)

Plain language, short:
- What changed and why, with file paths.
- How you verified it: commands run, test counts, screenshots compared.
- What you could not verify, said plainly.
- Anything you need from me.

Keep `START-HERE.md` §3 "Current state" and §4 "Open work" up to date, so the next developer can take over from you the same way.
