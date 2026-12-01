#!/bin/sh
# Runs cargo for Windows on Arm (aarch64-pc-windows-msvc) from macOS, for example
#   tools/cargo-windows.sh build --locked --release -p featherclip-windows
#
# Needs: Homebrew llvm and lld (clang-cl, clang, lld-link, llvm-lib, llvm-rc),
# `rustup target add aarch64-pc-windows-msvc`, and the MSVC CRT and Windows SDK that
# cargo-xwin downloads (`cargo install cargo-xwin --locked`; this script runs
# `cargo xwin env` once to fetch them, which accepts Microsoft's licence for them).
#
# cargo-xwin's own environment is not used: it passes the SDK includes in clang-cl syntax
# (`/imsvc`), but ring builds its C code with plain `clang` on Arm64 Windows, which reads
# `/imsvc` as a file name. `-Xclang -internal-isystem` is understood by both drivers and keeps
# clang's own arm_neon.h ahead of the MSVC one (blake3's NEON code needs clang's).
set -eu
target=aarch64-pc-windows-msvc
for llvm in /opt/homebrew/opt/llvm /opt/homebrew/opt/llvm@22 /usr/local/opt/llvm; do
    if [ -x "$llvm/bin/clang-cl" ]; then PATH="$llvm/bin:$PATH"; break; fi
done
for lld in /opt/homebrew/opt/lld /opt/homebrew/opt/lld@22 /usr/local/opt/lld; do
    if [ -x "$lld/bin/lld-link" ]; then PATH="$lld/bin:$PATH"; break; fi
done
export PATH

xwin="${XWIN_CACHE_DIR:-$HOME/Library/Caches/cargo-xwin}/xwin"
if [ ! -e "$xwin/DONE" ]; then
    cargo xwin env --target "$target" >/dev/null
fi

flags="--target=$target -Wno-unused-command-line-argument"
for folder in crt/include sdk/include/ucrt sdk/include/um sdk/include/shared sdk/include/winrt; do
    flags="$flags -Xclang -internal-isystem -Xclang $xwin/$folder"
done
libs="-Lnative=$xwin/crt/lib/aarch64 -Lnative=$xwin/sdk/lib/um/aarch64 -Lnative=$xwin/sdk/lib/ucrt/aarch64"

export CC_aarch64_pc_windows_msvc=clang-cl
export CXX_aarch64_pc_windows_msvc=clang-cl
export AR_aarch64_pc_windows_msvc=llvm-lib
export CFLAGS_aarch64_pc_windows_msvc="$flags"
export CXXFLAGS_aarch64_pc_windows_msvc="$flags"
export CARGO_TARGET_AARCH64_PC_WINDOWS_MSVC_LINKER=lld-link
# The C runtime is linked in (crt-static), so no Visual C++ redistributable is needed; its
# libraries reference PDBs that are not shipped (warning LNK4099, harmless).
export CARGO_TARGET_AARCH64_PC_WINDOWS_MSVC_RUSTFLAGS="$libs -C target-feature=+crt-static -C link-arg=/ignore:4099 ${FEATHERCLIP_WINDOWS_RUSTFLAGS:-}"
# Resource compiler for the icon and manifest (embed-resource).
export RC_aarch64_pc_windows_msvc=llvm-rc
export RC=llvm-rc
# --target goes right after the subcommand, ahead of any "--" (clippy -- -D warnings).
subcommand=$1
shift
exec cargo "$subcommand" --target "$target" "$@"
