#!/bin/bash
# Builds FeatherClip for Windows on Arm (Snapdragon, Windows 11) from macOS:
#   native/dist/FeatherClip-<version>-windows-arm64-setup.exe  (per-user installer, makensis)
#   native/dist/FeatherClip-<version>-windows-arm64.zip        (portable: unzip and run)
# Cross-compiles with tools/cargo-windows.sh (clang-cl, lld-link and the MSVC SDK from
# cargo-xwin; see that script). Needs `brew install llvm lld makensis`.
# The files are not code-signed, so Windows SmartScreen asks once before running them.
set -euo pipefail
# The owner's machine sets its toolchain paths here; elsewhere they come from the environment.
if [ -f "$HOME/Claude AI/env.sh" ]; then source "$HOME/Claude AI/env.sh"; fi
root="$(cd "$(dirname "$0")/.." && pwd)"
cd "$root/native"
version="$(sed -n 's/^version = "\(.*\)"/\1/p' Cargo.toml | head -1)"
"$root/tools/cargo-windows.sh" build --locked --release -p featherclip-windows
target="$(cargo metadata --locked --format-version 1 --no-deps | python3 -c 'import json,sys; print(json.load(sys.stdin)["target_directory"])')"

dist="$root/native/dist"
stage="$dist/FeatherClip-$version-windows-arm64"
rm -rf "$stage"
mkdir -p "$stage"
cp "$target/aarch64-pc-windows-msvc/release/FeatherClip.exe" "$stage/"
install -m 644 "$root/native/LICENSE" "$stage/LICENSE.txt"
install -m 644 "$root/native/desktop/fonts/LICENSE.txt" "$stage/LiberationSans-LICENSE.txt"

setup="$dist/FeatherClip-$version-windows-arm64-setup.exe"
# makensis crashes (bad_alloc) without a UTF-8 locale.
LC_ALL=en_US.UTF-8 LANG=en_US.UTF-8 makensis -V2 -DVERSION="$version" -DARCH=arm64 -DSOURCE="$stage" -DOUTPUT="$setup" "$root/native/windows/installer.nsi"

zip="$dist/FeatherClip-$version-windows-arm64.zip"
rm -f "$zip"
(cd "$dist" && zip -qr -X "$zip" "$(basename "$stage")")

shasum -a 256 "$setup" "$zip" "$stage/FeatherClip.exe"
