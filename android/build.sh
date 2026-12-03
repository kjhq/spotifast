#!/usr/bin/env bash
# Builds libspotifast.so with cargo, then the APK with Gradle.
# Usage: android/build.sh [install]   (install: adb install -r on the connected device)
# SPOTIFAST_ABIS picks the ABIs, space separated: arm64-v8a (phones, the default)
# and x86_64 (the emulator on a PC).
# Needs the Android SDK at $ANDROID_HOME (default ~/Android/Sdk) with NDK 30.0.16248370,
# `rustup target add aarch64-linux-android` (and x86_64-linux-android for the
# emulator), and JDK 17+ at $JAVA_HOME.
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
export ANDROID_NDK_HOME="$ndk" ANDROID_NDK_ROOT="$ndk"
target_dir="${CARGO_TARGET_DIR:-$root/target}"
abis="${SPOTIFAST_ABIS:-arm64-v8a}"

for abi in $abis; do
    case "$abi" in
        arm64-v8a) triple=aarch64-linux-android ;;
        x86_64) triple=x86_64-linux-android ;;
        *) echo "unknown ABI $abi (arm64-v8a or x86_64)" >&2; exit 1 ;;
    esac
    env_triple="${triple//-/_}"
    upper="$(echo "$env_triple" | tr '[:lower:]' '[:upper:]')"
    export "CC_$env_triple=$tc/$triple$api-clang"
    export "CXX_$env_triple=$tc/$triple$api-clang++"
    export "AR_$env_triple=$tc/llvm-ar"
    export "CARGO_TARGET_${upper}_LINKER=$tc/$triple$api-clang"
    # Without the default features: MilkDrop's projectM links desktop OpenGL and
    # GNU OpenMP, and Soloist is the desktop's own Connect speaker.
    # SPOTIFAST_FEATURES=demo makes a test build that can open on sample data.
    cargo build --manifest-path "$root/Cargo.toml" --lib --target "$triple" --profile android \
        --no-default-features ${SPOTIFAST_FEATURES:+--features "$SPOTIFAST_FEATURES"}
    libs="$here/app/src/main/jniLibs/$abi"
    mkdir -p "$libs"
    cp "$target_dir/$triple/android/libspotifast.so" "$libs/"
    # GameActivity's glue and any C++ in the library link against the shared libc++.
    cp "$ndk/toolchains/llvm/prebuilt/linux-x86_64/sysroot/usr/lib/$triple/libc++_shared.so" "$libs/"
done

export JAVA_HOME="${JAVA_HOME:-$HOME/.jdks/jdk-21.0.12.1+1}"
(cd "$here" && ./gradlew -q assembleDebug -Pabis="${abis// /,}")
apk="$here/app/build/outputs/apk/debug/app-debug.apk"
echo "$apk"
if [ "${1:-}" = install ]; then
    adb install -r "$apk"
fi
