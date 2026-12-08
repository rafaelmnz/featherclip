#!/bin/bash
# Builds the FeatherClip macOS app (Apple silicon) and its disk image:
# native/dist/FeatherClip.app and native/dist/FeatherClip-<version>-macos-arm64.dmg.
# Signs with the identity in $FEATHERCLIP_SIGN_IDENTITY (default: the self-signed
# "FeatherClip Dev" certificate, which keeps Accessibility permission across builds).
# Developer ID signing and notarization need the owner's Apple account: not done here.
set -euo pipefail
# Toolchain paths: $FEATHERCLIP_ENV, or the owner's machine's env file; elsewhere they come
# from the environment.
env_file="${FEATHERCLIP_ENV:-/Volumes/980 Pro/Applications/AI/env.sh}"
if [ -f "$env_file" ]; then source "$env_file"; fi
root="$(cd "$(dirname "$0")/.." && pwd)"
identity="${FEATHERCLIP_SIGN_IDENTITY:-FeatherClip Dev}"
cd "$root/native"
version="$(sed -n 's/^version = "\(.*\)"/\1/p' Cargo.toml | head -1)"
cargo --config "$("$root/tools/remap-paths.sh" "$root" aarch64-apple-darwin)" \
    build --locked --release -p featherclip-macos --target aarch64-apple-darwin
target="$(cargo metadata --locked --format-version 1 --no-deps | python3 -c 'import json,sys; print(json.load(sys.stdin)["target_directory"])')"

dist="$root/native/dist"
app="$dist/FeatherClip.app"
rm -rf "$app"
mkdir -p "$app/Contents/MacOS" "$app/Contents/Resources"
"$root/tools/check-path-leaks.sh" "$target/aarch64-apple-darwin/release/featherclip-macos"
install -m 755 "$target/aarch64-apple-darwin/release/featherclip-macos" "$app/Contents/MacOS/FeatherClip"
# macOS 26 shows icons in its own layered style only from an asset catalog: compile the
# Icon Composer file (native/macos/FeatherClip.icon) when Xcode is installed, which also
# writes the .icns for older systems. Without Xcode the prebuilt .icns is used.
xcode="${XCODE_DEVELOPER_DIR:-/Applications/Xcode.app/Contents/Developer}"
if [ -d "$xcode" ] && DEVELOPER_DIR="$xcode" xcrun --find actool >/dev/null 2>&1; then
  icons="$(mktemp -d)"
  DEVELOPER_DIR="$xcode" xcrun actool --compile "$icons" --platform macosx --minimum-deployment-target 14.0 \
    --app-icon FeatherClip --output-partial-info-plist "$icons/partial.plist" "$root/native/macos/FeatherClip.icon" >/dev/null
  cp "$icons/Assets.car" "$icons/FeatherClip.icns" "$app/Contents/Resources/"
  rm -rf "$icons"
else
  echo "Xcode not found: using the prebuilt FeatherClip.icns (macOS 26 frames it in a gray square)" >&2
  cp "$root/native/macos/FeatherClip.icns" "$app/Contents/Resources/FeatherClip.icns"
fi
# Liberation Sans is compiled into the binary; its licence travels with the app.
cp "$root/native/desktop/fonts/LICENSE.txt" "$app/Contents/Resources/LiberationSans-LICENSE.txt"
cat > "$app/Contents/Info.plist" <<PLIST
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
  <key>CFBundleExecutable</key><string>FeatherClip</string>
  <key>CFBundleIdentifier</key><string>app.featherclip</string>
  <key>CFBundleName</key><string>FeatherClip</string>
  <key>CFBundleDisplayName</key><string>FeatherClip</string>
  <key>CFBundleIconFile</key><string>FeatherClip</string>
  <key>CFBundleIconName</key><string>FeatherClip</string>
  <key>CFBundlePackageType</key><string>APPL</string>
  <key>CFBundleShortVersionString</key><string>$version</string>
  <key>CFBundleVersion</key><string>$version</string>
  <key>LSMinimumSystemVersion</key><string>14.0</string>
  <key>LSApplicationCategoryType</key><string>public.app-category.productivity</string>
  <key>LSUIElement</key><true/>
  <key>NSHighResolutionCapable</key><true/>
  <key>NSLocalNetworkUsageDescription</key><string>FeatherClip syncs your clipboard with your own devices on this network.</string>
</dict>
</plist>
PLIST
codesign --force --options runtime --timestamp=none --sign "$identity" "$app"
codesign --verify --strict "$app"

dmg="$dist/FeatherClip-$version-macos-arm64.dmg"
stage="$(mktemp -d)"
trap 'rm -rf "$stage"' EXIT
cp -R "$app" "$stage/"
ln -s /Applications "$stage/Applications"
rm -f "$dist"/FeatherClip-*-macos-arm64.dmg
hdiutil create -quiet -volname "FeatherClip" -srcfolder "$stage" -fs APFS -format UDZO "$dmg"
codesign --force --timestamp=none --sign "$identity" "$dmg"
ls -l "$dmg"
