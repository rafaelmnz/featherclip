#!/bin/sh
set -eu

if [ "$#" -ne 1 ]; then
    printf 'Usage: %s PACKAGE.deb\n' "$0" >&2
    exit 2
fi
package=$1
if [ "$(dpkg-deb -f "$package" Package)" != featherclip ] ||
    [ "$(dpkg-deb -f "$package" Architecture)" != "$(dpkg --print-architecture)" ]; then
    printf 'Use a FeatherClip package for this desktop architecture.\n' >&2
    exit 2
fi
version=$(dpkg-deb -f "$package" Version)
stage=$(mktemp -d)
trap 'rm -rf -- "$stage"' EXIT HUP INT TERM
dpkg-deb -x "$package" "$stage"

prefix="$HOME/.local"
data_dir=${XDG_DATA_HOME:-$prefix/share}
binary="$prefix/bin/featherclip"
previous=crosspaste-native
launcher="$data_dir/applications/featherclip.desktop"
icon="$data_dir/pixmaps/featherclip.png"
extension_path=gnome-shell/extensions/featherclip@featherclip.local
extension_source="$stage/usr/share/$extension_path"
extension="$data_dir/$extension_path"
test -f "$extension_source/metadata.json"
test -f "$extension_source/extension.js"
FEATHERCLIP_DATA_DIR="$stage/check" "$stage/usr/bin/featherclip" --check-db

sed -e "s|^Exec=featherclip|Exec=$binary|" \
    -e "s|^Icon=featherclip$|Icon=$icon|" \
    "$stage/usr/share/applications/featherclip.desktop" >"$stage/featherclip.desktop"
if command -v desktop-file-validate >/dev/null 2>&1; then
    desktop-file-validate "$stage/featherclip.desktop"
fi
install -d "$prefix/bin" "$data_dir/applications" "$data_dir/pixmaps" "$extension"

running_preview_pids() {
    ps -u "$(id -u)" -o pid=,args= | awk -v executable="$binary" \
        -v legacy="$prefix/bin/$previous" '$2 == executable || $2 == legacy {print $1}'
}

if ! cmp -s "$stage/usr/bin/featherclip" "$binary"; then
    old_pids=$(running_preview_pids)
    if [ -n "$old_pids" ]; then
        printf '%s\n' "$old_pids" | while IFS= read -r pid; do
            [ -n "$pid" ] && kill -- "$pid"
        done
        for attempt in 1 2 3 4 5 6 7 8 9 10; do
            [ -z "$(running_preview_pids)" ] && break
            sleep 0.2
        done
        if [ -n "$(running_preview_pids)" ]; then
            printf 'The previous clipboard app is still running.\n' >&2
            exit 1
        fi
    fi
    install -m 755 "$stage/usr/bin/featherclip" "$binary"
fi
install -m 644 "$stage/usr/share/pixmaps/featherclip.png" "$icon"
install -m 644 "$stage/featherclip.desktop" "$launcher"
cp -R "$extension_source/." "$extension/"
rm -f -- "$extension/tray-monochrome.png" "$extension/tray-monochrome.svg"
cmp "$stage/usr/bin/featherclip" "$binary"
diff -qr "$extension_source" "$extension"
# Retire launchers and binaries installed by the earlier cloud preview.
rm -f -- "$prefix/bin/$previous" "$data_dir/applications/$previous.desktop" "$data_dir/pixmaps/$previous.png"
printf 'Installed FeatherClip %s and its GNOME Shell extension.\n' "$version"

if [ -z "$(running_preview_pids)" ]; then
    native_dir=$(CDPATH='' cd -- "$(dirname -- "$0")" && pwd)
    FEATHERCLIP_DATA_DIR=${FEATHERCLIP_DATA_DIR:-"$native_dir/target/reference-profile"} \
        gio launch "$launcher"
fi
