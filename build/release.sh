#!/bin/sh
# Build, test and package FeatherClip for Debian/Ubuntu inside the Linux container.
# Usage: build/release.sh [arm64|amd64]   (amd64 runs under emulation and is slow on Apple silicon)
set -eu
here=$(CDPATH='' cd -- "$(dirname -- "$0")" && pwd)
arch=${1:-arm64}
case "$arch" in
  arm64) triple=aarch64-unknown-linux-gnu; platform= ;;
  amd64) triple=x86_64-unknown-linux-gnu; platform="--platform linux/amd64" ;;
  *) echo "unknown architecture $arch" >&2; exit 2 ;;
esac
# shellcheck disable=SC2086
"$here/run.sh" $platform -- sh -c "
set -eu
cd /work
sysroot=\$(rustc --print sysroot)
# Strip build-machine paths from the binary (panic locations, embedded UI sources).
export RUSTFLAGS=\"--remap-path-prefix=/work=/src --remap-path-prefix=/cargo/registry/src=/registry --remap-path-prefix=\$sysroot=/rust --remap-path-prefix=/rustc=/rust\"
rustup target add $triple >/dev/null 2>&1 || true
cargo build --release --locked --target $triple -p featherclip
cargo test --release --locked --target $triple -p featherclip -p featherclip-desktop -p featherclip-core 2>&1 | grep -E '^test |test result'
bin=/target/$triple/release/featherclip
d=\$(mktemp -d); FEATHERCLIP_DATA_DIR=\$d \$bin --check-db
echo path-leaks: \$(strings -n 6 \$bin | grep -cE '/work/|/cargo/registry|/workspace|/rustc/|/rustup' || true)
rm -rf dist
SOURCE_DATE_EPOCH=\${SOURCE_DATE_EPOCH:-1763856000} ./linux/package-deb.sh /work/dist $arch
sha256sum dist/*.deb
"
