#!/bin/sh
# Fails when a built binary still names a folder of the machine that built it.
#   tools/check-path-leaks.sh <binary>...
set -eu
status=0
for binary in "$@"; do
    count=$(strings -n 6 "$binary" | grep -cE "$HOME|/Users/|/cargo/registry|/rustup/|/rustc/[0-9a-f]{8}" || true)
    echo "path-leaks: $count in $(basename "$binary")"
    if [ "$count" -ne 0 ]; then
        strings -n 6 "$binary" | grep -E "$HOME|/Users/|/cargo/registry|/rustup/|/rustc/[0-9a-f]{8}" | head -5 >&2
        status=1
    fi
done
exit $status
