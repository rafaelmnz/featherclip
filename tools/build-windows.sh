#!/bin/bash
# Builds FeatherClip for Windows 11 from macOS, for Arm (Snapdragon; the default) or for
# Intel/AMD with `tools/build-windows.sh x64`:
#   native/dist/FeatherClip-<version>-windows-<arch>-setup.exe  (per-user installer, makensis)
#   native/dist/FeatherClip-<version>-windows-<arch>.zip        (portable: unzip and run)
# Cross-compiles with tools/cargo-windows.sh (clang-cl, lld-link and the MSVC SDK from
# cargo-xwin; see that script). Needs `brew install llvm lld makensis`.
# The files are not code-signed, so Windows SmartScreen asks once before running them.
set -euo pipefail
# Toolchain paths: $FEATHERCLIP_ENV, or the owner's machine's env file; elsewhere they come
# from the environment.
env_file="${FEATHERCLIP_ENV:-/Volumes/980 Pro/Applications/AI/env.sh}"
if [ -f "$env_file" ]; then source "$env_file"; fi
root="$(cd "$(dirname "$0")/.." && pwd)"
cd "$root/native"
arch="${1:-arm64}"
case "$arch" in
    arm64) triple=aarch64-pc-windows-msvc ;;
    x64) triple=x86_64-pc-windows-msvc ;;
    *) echo "usage: $0 [arm64|x64]" >&2; exit 2 ;;
esac
export FEATHERCLIP_WINDOWS_ARCH="$arch"
version="$(sed -n 's/^version = "\(.*\)"/\1/p' Cargo.toml | head -1)"
"$root/tools/cargo-windows.sh" build --locked --release -p featherclip-windows
target="$(cargo metadata --locked --format-version 1 --no-deps | python3 -c 'import json,sys; print(json.load(sys.stdin)["target_directory"])')"

dist="$root/native/dist"
stage="$dist/FeatherClip-$version-windows-$arch"
rm -rf "$stage"
mkdir -p "$stage"
"$root/tools/check-path-leaks.sh" "$target/$triple/release/FeatherClip.exe"
cp "$target/$triple/release/FeatherClip.exe" "$stage/"
install -m 644 "$root/native/LICENSE" "$stage/LICENSE.txt"
install -m 644 "$root/native/desktop/fonts/LICENSE.txt" "$stage/LiberationSans-LICENSE.txt"

setup="$dist/FeatherClip-$version-windows-$arch-setup.exe"
# makensis crashes (bad_alloc) without a UTF-8 locale.
LC_ALL=en_US.UTF-8 LANG=en_US.UTF-8 makensis -V2 -DVERSION="$version" -DARCH="$arch" -DSOURCE="$stage" -DOUTPUT="$setup" "$root/native/windows/installer.nsi"

zip="$dist/FeatherClip-$version-windows-$arch.zip"
rm -f "$zip"
(cd "$dist" && zip -qr -X "$zip" "$(basename "$stage")")

shasum -a 256 "$setup" "$zip" "$stage/FeatherClip.exe"
