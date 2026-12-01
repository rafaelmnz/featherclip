#!/bin/sh
# Run a command inside the Linux build container with the project mounted at /work.
# Usage: build/run.sh [--platform linux/amd64] -- <command...>
# Images: featherclip-build (native) and featherclip-build-amd64 for --platform linux/amd64:
#   docker build [--platform linux/amd64 -t featherclip-build-amd64 | -t featherclip-build] build/
set -eu
here=$(CDPATH='' cd -- "$(dirname -- "$0")/.." && pwd)
# Downloaded crates are kept between runs: $FEATHERCLIP_CARGO_CACHE, or the owner's cache
# folder when it exists, or ~/.cache/featherclip-cargo.
if [ -n "${FEATHERCLIP_CARGO_CACHE:-}" ]; then cache=$FEATHERCLIP_CARGO_CACHE
elif [ -d "$HOME/Claude AI/build-cache" ]; then cache="$HOME/Claude AI/build-cache/featherclip-cargo"
else cache="$HOME/.cache/featherclip-cargo"; fi
mkdir -p "$cache"
platform=
if [ "${1:-}" = --platform ]; then platform="--platform $2"; shift 2; fi
[ "${1:-}" = -- ] && shift
# shellcheck disable=SC2086
exec docker run --rm $platform \
  -v "$here/native:/work" \
  -v "$cache:/cargo/registry" \
  -v featherclip-target-05${platform:+-amd64}:/target \
  -e CARGO_TARGET_DIR=/target -e CARGO_TERM_COLOR=never \
  featherclip-build${platform:+-amd64} "$@"
