#!/usr/bin/env bash
# Builds libspotifast.so for arm64 phones with cargo, then the APK with Gradle.
# Usage: android/build.sh [install]   (install: adb install -r on the connected phone)
# Needs the Android SDK at $ANDROID_HOME (default ~/Android/Sdk) with NDK 30.0.16248370,
# `rustup target add aarch64-linux-android`, and JDK 17+ at $JAVA_HOME.
set -euo pipefail
here="$(cd "$(dirname "$0")" && pwd)"
root="$(dirname "$here")"
# The first SDK that has the NDK this project builds with.
for sdk in "${ANDROID_HOME:-}" "${ANDROID_SDK_ROOT:-}" "$HOME/Android/Sdk"; do
    if [ -n "$sdk" ] && [ -d "$sdk/ndk/30.0.16248370" ]; then
        export ANDROID_HOME="$sdk"
        break
    fi
done
ndk="$ANDROID_HOME/ndk/30.0.16248370"
[ -d "$ndk" ] || { echo "NDK 30.0.16248370 not found under \$ANDROID_HOME or ~/Android/Sdk" >&2; exit 1; }
printf 'sdk.dir=%s\n' "$ANDROID_HOME" > "$here/local.properties"
tc="$ndk/toolchains/llvm/prebuilt/linux-x86_64/bin"
api=31
export CC_aarch64_linux_android="$tc/aarch64-linux-android$api-clang"
export CXX_aarch64_linux_android="$tc/aarch64-linux-android$api-clang++"
export AR_aarch64_linux_android="$tc/llvm-ar"
export CARGO_TARGET_AARCH64_LINUX_ANDROID_LINKER="$tc/aarch64-linux-android$api-clang"
export ANDROID_NDK_HOME="$ndk" ANDROID_NDK_ROOT="$ndk"
target_dir="${CARGO_TARGET_DIR:-$root/target}"

# Without the default features: MilkDrop's projectM links desktop OpenGL and
# GNU OpenMP, and Soloist is the desktop's own Connect speaker.
cargo build --manifest-path "$root/Cargo.toml" --lib --target aarch64-linux-android --profile android \
    --no-default-features
libs="$here/app/src/main/jniLibs/arm64-v8a"
mkdir -p "$libs"
cp "$target_dir/aarch64-linux-android/android/libspotifast.so" "$libs/"
# GameActivity's glue and any C++ in the library link against the shared libc++.
cp "$ndk/toolchains/llvm/prebuilt/linux-x86_64/sysroot/usr/lib/aarch64-linux-android/libc++_shared.so" "$libs/"

export JAVA_HOME="${JAVA_HOME:-$HOME/.jdks/jdk-21.0.12.1+1}"
(cd "$here" && ./gradlew -q assembleDebug)
apk="$here/app/build/outputs/apk/debug/app-debug.apk"
echo "$apk"
if [ "${1:-}" = install ]; then
    adb install -r "$apk"
fi
