#!/bin/sh
# Render the real desktop UI (native/desktop/ui/featherclip.slint) with sample data to
# build/preview/*.png. Headless (software renderer), so it runs natively on macOS or Linux
# without a desktop session. Usage: ./build/preview.sh [output-folder]
set -eu
here=$(CDPATH='' cd -- "$(dirname -- "$0")/.." && pwd)
out=${1:-"$here/build/preview"}
mkdir -p "$out"
out=$(CDPATH='' cd -- "$out" && pwd)
cd "$here/tools/ui-preview"
CARGO_TARGET_DIR="$here/build/preview-target" cargo build --release --quiet
OUT="$out" "$here/build/preview-target/release/ui-preview"
echo "Rendered to $out"
