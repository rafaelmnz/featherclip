#!/bin/sh
set -eu
umask 022
native_dir=$(CDPATH='' cd -- "$(dirname -- "$0")" && pwd)
repo_dir=$(dirname -- "$native_dir")
icons="$repo_dir/desktop/ui/icons"
license="$native_dir/LICENSE"
if [ ! -f "$license" ]; then
    license="$repo_dir/LICENSE"
fi
output_dir=${1:-"$native_dir/target/dist"}
target_dir=${CARGO_TARGET_DIR:-$native_dir/target}
architecture=${2:-arm64}
version=$(awk -F '"' '/^version = / {print $2; exit}' "$native_dir/Cargo.toml")
[ -n "$version" ] || version=$(awk -F '"' '/^version = / {print $2; exit}' "$repo_dir/Cargo.toml")
package=featherclip

case "$architecture" in
    arm64)
        binary="$target_dir/aarch64-unknown-linux-gnu/release/$package"
        machine=AArch64
        ;;
    amd64)
        binary="$target_dir/x86_64-unknown-linux-gnu/release/$package"
        [ -f "$binary" ] || binary="$target_dir/release/$package"
        machine='Advanced Micro Devices X86-64'
        ;;
    *)
        printf 'Unsupported Debian architecture: %s\n' "$architecture" >&2
        exit 1
        ;;
esac
if ! readelf -h "$binary" | grep -q "Machine:.*$machine"; then
    printf 'Build the %s release binary before packaging.\n' "$architecture" >&2
    exit 1
fi

stage=$(mktemp -d)
trap 'rm -rf -- "$stage"' EXIT HUP INT TERM
mkdir -p "$output_dir"
install -d -m 755 "$stage/DEBIAN" "$stage/usr/bin" "$stage/usr/share/applications" \
    "$stage/usr/share/pixmaps" "$stage/usr/share/doc/$package" \
    "$stage/usr/share/icons/hicolor/scalable/apps" "$stage/usr/share/icons/hicolor/512x512/apps"
install -m 755 "$binary" "$stage/usr/bin/$package"
install -m 644 "$icons/featherclip.png" \
    "$stage/usr/share/pixmaps/$package.png"
install -m 644 "$icons/featherclip.svg" "$stage/usr/share/icons/hicolor/scalable/apps/$package.svg"
install -m 644 "$icons/featherclip.png" "$stage/usr/share/icons/hicolor/512x512/apps/$package.png"
install -m 644 "$license" "$stage/usr/share/doc/$package/LICENSE"
install -m 644 "$native_dir/CHANGELOG.md" "$stage/usr/share/doc/$package/CHANGELOG.md"
install -m 644 "$icons/LICENSE" "$stage/usr/share/doc/$package/material-icons-LICENSE"
shell_extension="$stage/usr/share/gnome-shell/extensions/featherclip@featherclip.local"
install -d -m 755 "$shell_extension"
install -m 644 "$native_dir/gnome-extension/extension.js" "$native_dir/gnome-extension/metadata.json" \
    "$native_dir/gnome-extension/terminal-apps.txt" "$native_dir/gnome-extension/file-managers.txt" "$native_dir/gnome-extension/stylesheet.css" "$shell_extension"
install -m 644 "$icons/featherclip-tray.svg" "$shell_extension/tray-color.svg"
# Keep the regular PNG path used by older running GNOME extension instances.
install -m 644 "$icons/featherclip-tray.png" "$shell_extension/tray-color.png"
cat > "$stage/usr/share/applications/$package.desktop" <<'DESKTOP'
[Desktop Entry]
Type=Application
Name=FeatherClip
Comment=Clipboard history
Exec=featherclip
Icon=featherclip
Categories=Utility;
Terminal=false
Actions=ClipboardHistory;

[Desktop Action ClipboardHistory]
Name=Clipboard History
Exec=featherclip --toggle-history
DESKTOP

cat > "$stage/DEBIAN/control" <<CONTROL
Package: $package
Version: $version
Section: utils
Priority: optional
Architecture: $architecture
Maintainer: FeatherClip <noreply@featherclip.local>
Installed-Size: $(du -sk "$stage/usr" | cut -f1)
Depends: libc6 (>= 2.35), libgcc-s1, libfontconfig1, libglib2.0-bin, libxkbcommon0, libxkbcommon-x11-0, libx11-6, libx11-xcb1, libxcb1, libxcursor1, libxi6, libwayland-client0, libwayland-cursor0, fonts-dejavu-core, fonts-liberation, tesseract-ocr, tesseract-ocr-eng, curl, ca-certificates
Recommends: xdg-desktop-portal, zenity, fonts-noto-color-emoji
Conflicts: crosspaste-native
Replaces: crosspaste-native
Description: FeatherClip clipboard history
 A Slint clipboard interface using SQLite FTS5 for local history.
CONTROL
chmod -R go-w,a+rX "$stage"
if [ "${SOURCE_DATE_EPOCH+x}" = x ]; then
    find "$stage" -exec touch -h -d "@$SOURCE_DATE_EPOCH" {} +
fi
dpkg-deb --build --root-owner-group -Zxz "$stage" "$output_dir/featherclip_${version}_${architecture}.deb"
