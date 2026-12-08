#!/bin/bash
# Builds the FeatherClip Android APK: Rust core (JNI) + Kotlin/Compose app.
set -euo pipefail
# Toolchain paths: $FEATHERCLIP_ENV, or the owner's machine's env file; elsewhere they come
# from the environment.
env_file="${FEATHERCLIP_ENV:-/Volumes/980 Pro/Applications/AI/env.sh}"
if [ -f "$env_file" ]; then source "$env_file"; fi
root="$(cd "$(dirname "$0")/.." && pwd)"
export ANDROID_NDK_HOME="${ANDROID_NDK_HOME:-$(ls -d "$ANDROID_HOME"/ndk/* | sort -V | tail -1)}"
cd "$root/native"
cargo ndk -t arm64-v8a --platform 31 build --locked --release --lib -p featherclip-android \
    --config "$("$root/tools/remap-paths.sh" "$root" aarch64-linux-android)"
# Only FeatherClip's own library: copying every artifact once shipped stray iroh libraries.
target="$(cargo metadata --locked --format-version 1 --no-deps | python3 -c 'import json,sys; print(json.load(sys.stdin)["target_directory"])')"
mkdir -p "$root/android/app/src/main/jniLibs/arm64-v8a"
"$root/tools/check-path-leaks.sh" "$target/aarch64-linux-android/release/libfeatherclip.so"
install -m 755 "$target/aarch64-linux-android/release/libfeatherclip.so" "$root/android/app/src/main/jniLibs/arm64-v8a/libfeatherclip.so"
cp "$root/native/linux/CHANGELOG.md" "$root/android/app/src/main/assets/CHANGELOG.md"
cd "$root/android"
./gradlew --no-daemon assembleRelease "$@"
ls -l "$root/android/app/build/outputs/apk/release/"
# The owner syncs the APK to the phone from Downloads: keep only the newest one there.
version="$(sed -n 's/.*versionName = "\(.*\)".*/\1/p' "$root/android/app/build.gradle.kts")"
find "$HOME/Downloads" -maxdepth 1 -name 'FeatherClip-*-android-arm64.apk' ! -name "FeatherClip-$version-android-arm64.apk" -delete
cp "$root/android/app/build/outputs/apk/release/app-release.apk" "$HOME/Downloads/FeatherClip-$version-android-arm64.apk"
echo "Copied to ~/Downloads/FeatherClip-$version-android-arm64.apk"
