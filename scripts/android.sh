#!/usr/bin/env bash
# Android build, install and log helpers for the Geodesic tablet target.
set -euo pipefail

ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
export ANDROID_HOME="${ANDROID_HOME:-$HOME/Android/Sdk}"
export ANDROID_NDK_ROOT="${ANDROID_NDK_ROOT:-$ANDROID_HOME/ndk/30.0.16248370}"
export JAVA_HOME="${JAVA_HOME:-/usr/lib/jvm/java-21-openjdk}"
export PATH="$ANDROID_HOME/platform-tools:$PATH"

APK="$ROOT/android/app/build/outputs/apk/debug/app-debug.apk"
ACTIVITY="org.geodesic.app/.MainActivity"
# Must match the manifest minSdk; the API level selects the NDK linker.
API_LEVEL=26

build() {
    # Rust uses its optimized release profile; Gradle intentionally produces a
    # debug APK because release signing is not configured for this project.
    cargo ndk -t arm64-v8a -P "$API_LEVEL" -o "$ROOT/android/app/src/main/jniLibs" \
        build -p geodesic_android --release --link-libcxx-shared
    strip_native_lib
    (cd "$ROOT/android" && ./gradlew :app:assembleDebug --console=plain)
    verify_apk
}

# Gradle has no strip tool for this ABI, so shrink the cdylib before packaging.
strip_native_lib() {
    local strip="$ANDROID_NDK_ROOT/toolchains/llvm/prebuilt/linux-x86_64/bin/llvm-strip"
    local lib="$ROOT/android/app/src/main/jniLibs/arm64-v8a/libgeodesic_android.so"
    if [[ -x "$strip" && -f "$lib" ]]; then
        "$strip" --strip-unneeded "$lib"
    fi
}

verify_apk() {
    local build_tools zipalign apksigner
    build_tools="$ANDROID_HOME/build-tools/37.0.0"
    zipalign="$build_tools/zipalign"
    apksigner="$build_tools/apksigner"

    [[ -f "$APK" ]] || {
        echo "APK not found: $APK" >&2
        return 1
    }
    [[ -x "$zipalign" && -x "$apksigner" ]] || {
        echo "Android build-tools 37.0.0 are required for APK verification" >&2
        return 1
    }

    stat -c 'APK: %n (%s bytes)' "$APK"
    unzip -lv "$APK" | awk '$NF ~ /^lib\// { print }'
    "$zipalign" -c -P 16 -v 4 "$APK"
    "$apksigner" verify --verbose "$APK"
}

install() {
    adb install -r "$APK"
}

run() {
    install
    adb shell am start -n "$ACTIVITY"
}

log() {
    adb logcat -s geodesic:V bevy:V wgpu:W AndroidRuntime:E
}

case "${1:-build}" in
    build) build ;;
    verify) verify_apk ;;
    install) install ;;
    run) run ;;
    log) log ;;
    *)
        echo "usage: $0 [build|verify|install|run|log]" >&2
        exit 2
        ;;
esac
