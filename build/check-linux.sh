#!/bin/sh
# cargo check/build of the Linux app inside the arm64 build container (workspace mounted at /work).
set -eu
here=$(CDPATH='' cd -- "$(dirname -- "$0")/.." && pwd)
# Downloaded crates are kept between runs: $FEATHERCLIP_CARGO_CACHE, or the owner's cache
# folder when it exists, or ~/.cache/featherclip-cargo.
if [ -n "${FEATHERCLIP_CARGO_CACHE:-}" ]; then cache=$FEATHERCLIP_CARGO_CACHE
elif [ -d "$HOME/Claude AI/build-cache" ]; then cache="$HOME/Claude AI/build-cache/featherclip-cargo"
else cache="$HOME/.cache/featherclip-cargo"; fi
mkdir -p "$cache"
exec docker run --rm \
  -v "$here/native:/work" \
  -v "$cache:/cargo/registry" \
  -v featherclip-target-05:/target \
  -e CARGO_TARGET_DIR=/target -e CARGO_TERM_COLOR=never \
  -w /work featherclip-build sh -c "${*:-cargo check -p featherclip}"
