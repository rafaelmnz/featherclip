# Building FeatherClip

Everything needed to build FeatherClip is in this repository: the Rust core, the
shared desktop app (Slint UI), the Linux, macOS and Windows layers, the Android app, the icons,
the build and packaging scripts, and the notes of every change (`REVIEW.md` §4, the
changelogs in `native/linux/CHANGELOG.md` and `android/app/src/main/assets/CHANGELOG.md`).
The only things left out are signing keys: bring your own (see "Signing").

Read `START-HERE.md` first for the layout and the project's rules, and `ARCHITECTURE.md`
for how the pieces fit together.

Every release is built on one Mac (Apple silicon): macOS natively, Linux in Docker,
Windows cross-compiled, Android with cargo-ndk and Gradle.

| Package | Command | Output in `native/dist/` |
|---|---|---|
| Linux arm64 | `./build/release.sh arm64` | `featherclip_<version>_arm64.deb` |
| Linux amd64 | `./build/release.sh amd64` | `featherclip_<version>_amd64.deb` |
| macOS | `./tools/build-macos.sh` | `FeatherClip.app`, `FeatherClip-<version>-macos-arm64.dmg` |
| Windows Arm64 | `./tools/build-windows.sh` | `FeatherClip-<version>-windows-arm64-setup.exe`, `.zip` |
| Windows x64 | `./tools/build-windows.sh x64` | `FeatherClip-<version>-windows-x64-setup.exe`, `.zip` |
| Android | `./tools/build-android.sh` | APK in `android/app/build/outputs/apk/release/` (copied to `~/Downloads`) |

`build/release.sh` deletes `native/dist` first: build the `.deb` files first, or copy each
package out before the next build.

## Exact versions used (0.9.4)

| Tool | Version | Pinned by |
|---|---|---|
| Rust | 1.100.0 | `rust-toolchain.toml`, `native/rust-toolchain.toml`, `build/Dockerfile` |
| Crates | exact versions | `native/Cargo.lock` (always build with `--locked`) |
| Slint | 1.19.1 | `native/*/Cargo.toml` (`=1.19.1`) |
| Linux build image | Ubuntu 22.04 (glibc 2.35 minimum) | `build/Dockerfile` |
| Docker | 29.10 | |
| LLVM, LLD (Windows cross-build) | Homebrew `llvm`/`lld` 22 | `tools/cargo-windows.sh` |
| cargo-xwin (MSVC CRT and Windows SDK download) | 0.23 | |
| NSIS (`makensis`) | 3.13 | |
| macOS (build machine) | 27.4, Apple silicon | |
| Xcode | 27.3 (for `actool`, the macOS 26 app icon) | |
| JDK | Temurin 21.0.13 | |
| Android SDK | platform `android-37.2`, build-tools 37.0.0 | `android/app/build.gradle.kts` |
| Android NDK | 30.0.16248370 | newest in `$ANDROID_HOME/ndk` |
| cargo-ndk | 4.1.2 | `cargo install cargo-ndk --version 4.1.2 --locked` |
| Gradle | 9.9.4 | `android/gradle/wrapper/gradle-wrapper.properties` |
| Android Gradle plugin, Kotlin Compose plugin | 9.7.0-alpha01, 2.5.20-Beta1 | `android/build.gradle.kts` |
| Node.js (icons only) | 24.22 | `tools/icons/package-lock.json` (Playwright's Chromium) |

## Linux (.deb, arm64 or amd64)

Built inside the Docker image so the binary runs on Ubuntu 22.04 and newer.

```sh
docker build -t featherclip-build build/                                   # arm64 (native)
docker build --platform linux/amd64 -t featherclip-build-amd64 build/      # amd64 (emulated)
./build/check-linux.sh "cargo clippy --locked -p featherclip -p featherclip-desktop -p featherclip-core --all-targets -- -D warnings"
./build/check-linux.sh "cargo test --locked -p featherclip-core -p featherclip-desktop -p featherclip"
touch native/desktop/build.rs        # refreshes the changelog shown in the app
./build/release.sh arm64             # or amd64 (emulated on Apple silicon, slow; uses featherclip-build-amd64)
```

The package lands in `native/dist/featherclip_<version>_<arch>.deb`. `release.sh` sets
`SOURCE_DATE_EPOCH` and strips build paths (`--remap-path-prefix`), and prints the
package's SHA-256 so two builds can be compared. Downloaded crates are cached in
`$FEATHERCLIP_CARGO_CACHE` (default `~/.cache/featherclip-cargo`).

## macOS (app and .dmg, Apple silicon, macOS 14 and newer)

```sh
xcode-select --install                     # command line tools
# Xcode 27.2 in /Applications (or set XCODE_DEVELOPER_DIR) for the macOS 26 app icon
FEATHERCLIP_SIGN_IDENTITY=- ./tools/build-macos.sh
```

This writes `native/dist/FeatherClip.app` and `native/dist/FeatherClip-<version>-macos-arm64.dmg`.
`FEATHERCLIP_SIGN_IDENTITY=-` signs ad hoc. The owner's builds use a self-signed
certificate named "FeatherClip Dev" (the default), which keeps the Accessibility
permission across rebuilds: create one in Keychain Access › Certificate Assistant ›
Create a Certificate (type Code Signing) to do the same. Without Xcode the script falls
back to the prebuilt `native/macos/FeatherClip.icns` (macOS 26 then frames the icon in
a gray square).

Development aids: `FEATHERCLIP_DATA_DIR=<folder>` (separate data), `FEATHERCLIP_DEBUG=1`
(logs to stderr), `FEATHERCLIP_SNAPSHOTS=<folder>` (renders every screen to PNG and quits).
`build/step2/windows.swift`, `build/step3/*.swift` and `build/step6/mouse.swift` are the
small tools used to test windows, keys, holds and drags (`swiftc -O x.swift -o x`).

## Windows (installer and zip, Arm64 or x64, Windows 11)

Cross-compiled on a Mac (Apple silicon); nothing is built on the Windows PC.

```sh
brew install llvm lld makensis
cargo install cargo-xwin --locked        # downloads the MSVC CRT and Windows SDK on first use
rustup target add aarch64-pc-windows-msvc x86_64-pc-windows-msvc
./tools/build-windows.sh                 # Arm64 (Snapdragon)
./tools/build-windows.sh x64             # Intel/AMD
```

This writes `native/dist/FeatherClip-<version>-windows-<arch>-setup.exe` (per-user installer, no
admin rights) and `native/dist/FeatherClip-<version>-windows-<arch>.zip` (portable).
`FEATHERCLIP_WINDOWS_ARCH=x64` makes `tools/cargo-windows.sh` target x64 for any cargo command. For checks,
`tools/cargo-windows.sh` runs any cargo command for the Windows target, for example
`tools/cargo-windows.sh clippy --locked -p featherclip-windows --all-targets -- -D warnings`
(run from `native/`). It sets clang-cl, lld-link, llvm-lib and llvm-rc, links the C runtime
statically, and passes the SDK headers in a form both clang and clang-cl read (ring builds its
C code with plain clang on Arm64 Windows). `makensis` needs a UTF-8 locale (the script sets it).
The files are not code-signed, so SmartScreen asks once. Icon: `node tools/icons/render-icons.js --windows`.

## Android (APK, arm64, Android 12 and newer)

```sh
export JAVA_HOME=<JDK 21> ANDROID_HOME=<Android SDK>
cargo install cargo-ndk --version 4.1.2 --locked
rustup target add aarch64-linux-android
./tools/build-android.sh                   # needs a release keystore (see "Signing")
# without a keystore: the cargo-ndk step of build-android.sh, then
cd android && ./gradlew assembleDebug
```

## Other generated files

- Icons: `(cd tools/icons && npm ci)`, then `node tools/icons/render-icons.js` (`--macos` for the .icns only). The
  SVGs in `assets/icon/` are the owner's artwork: do not change them.
- Emoji list: `python3 tools/emoji.py build/unicode/emoji-test.txt build/unicode/emoji-data.txt build/unicode/laptop-charset.txt`
  writes `native/desktop/ui/emoji.slint` (Unicode data files are included).
- UI previews without a desktop: `./build/preview.sh docs/design/screens`.

## Signing

Signing keys are personal and never committed (`.gitignore` keeps out `*.jks`,
`keystore.properties`, `*.p12`). With your own keys you get the same app, but the
signatures, and so the file checksums of the signed APK, app and DMG, differ from the
owner's. The unsigned Linux `.deb` can match byte for byte when built from the same commit
with the same image.

- Android: create `android/featherclip-release.jks` with `keytool -genkeypair` and
  `android/keystore.properties` with `storeFile`, `storePassword`, `keyAlias`, `keyPassword`.
- macOS: see above. Developer ID signing and notarization are not part of these scripts.

## Checked

A fresh clone built the Linux package byte for byte identical to the released 0.7.2 one
(`featherclip_0.7.2_arm64.deb`, SHA-256
`1cefabf9b4a780cf961a6001aad8ff132443a37aaecfa89ef1e27feacc9bd6f4`). Later releases are
built with the same scripts; their SHA-256s are listed on each GitHub release.
