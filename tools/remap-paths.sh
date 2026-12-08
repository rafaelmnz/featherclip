#!/bin/sh
# Prints a cargo --config value that replaces this machine's paths (the repository, the
# cargo cache, the toolchain, the home folder) in panic locations and other strings
# compiled into the binary, so release builds don't carry the builder's user name or
# folders. A TOML array, because these paths can contain spaces:
#   cargo --config "$("$root/tools/remap-paths.sh" "$root" aarch64-apple-darwin)" build …
# Linux release builds do the same in build/release.sh.
set -eu
root="$1"
target="$2"
cargo_home="${CARGO_HOME:-$HOME/.cargo}"
sysroot="$(rustc --print sysroot)"
flags=""
# When several prefixes match, rustc uses the last one: most specific last.
for pair in "$HOME=/home" "$root=/src" "$root/native=/src" "$cargo_home/registry/src=/registry" \
    "$cargo_home/git/checkouts=/git" "$sysroot=/rust" "/rustc=/rust"; do
    flags="$flags${flags:+, }'--remap-path-prefix=$pair'"
done
printf 'target.%s.rustflags=[%s]' "$target" "$flags"
