#!/bin/sh
# Fails when a built binary still names a folder of the machine that built it: the home
# folder, the repository, the cargo cache or the toolchain.
#   tools/check-path-leaks.sh <binary>...
# Paths from Rust's own build machines (/rustc/<commit>/library, /cargo/registry/<hash>
# in the precompiled standard library) and the NDK linker's version string are not this
# machine's and are not counted.
set -eu
root="$(cd "$(dirname "$0")/.." && pwd)"
cargo_home="${CARGO_HOME:-$HOME/.cargo}"
sysroot="$(rustc --print sysroot)"
patterns="$(mktemp)"
trap 'rm -f "$patterns"' EXIT
printf '%s\n' "$HOME" "$root" "$cargo_home" "$sysroot" "/Users/" > "$patterns"
status=0
for binary in "$@"; do
    count=$(strings -n 6 "$binary" | grep -cF -f "$patterns" || true)
    echo "path-leaks: $count in $(basename "$binary")"
    if [ "$count" -ne 0 ]; then
        strings -n 6 "$binary" | grep -F -f "$patterns" | head -5 >&2
        status=1
    fi
done
exit $status
