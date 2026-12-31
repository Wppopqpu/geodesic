#!/usr/bin/env bash
# Build the Linux and Android distribution artifacts for one source version.
set -euo pipefail

ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"

usage() {
    echo "usage: bash scripts/release.sh [--debug-android] NEW_DIRECTORY"
    echo
    echo "Creates a Linux x86_64 tarball, a signed arm64 APK, and SHA256SUMS."
    echo "Use --debug-android only for an explicitly debug-signed APK."
}

DEBUG_ANDROID=0
if [[ ${1:-} == "--debug-android" ]]; then
    DEBUG_ANDROID=1
    shift
fi
if [[ ${1:-} == "-h" || ${1:-} == "--help" ]]; then
    usage
    exit 0
fi
if [[ $# -ne 1 ]]; then
    usage
    exit 2
fi
if [[ "$(uname -s)" != Linux ]]; then
    echo "release packaging requires a Linux host" >&2
    exit 1
fi
for tool in cargo python3 tar sha256sum realpath mktemp sed head find; do
    if ! command -v "$tool" >/dev/null; then
        echo "missing required tool: $tool" >&2
        exit 1
    fi
done

case "$1" in
    /*) DEST="$1" ;;
    *) DEST="$PWD/$1" ;;
esac
if [[ -e "$DEST" || -L "$DEST" ]]; then
    echo "destination already exists: $DEST" >&2
    exit 1
fi

cd "$ROOT"
VERSION="$(
    cargo metadata --locked --no-deps --format-version 1 |
        python3 -c '
import json
import sys

packages = json.load(sys.stdin)["packages"]
versions = sorted({package["version"] for package in packages})
if len(versions) != 1:
    raise SystemExit(f"workspace packages have different versions: {versions}")
print(versions[0])
'
)"
ANDROID_VERSION="$(sed -nE 's/^[[:space:]]*versionName "([^"]+)".*/\1/p' \
    "$ROOT/android/app/build.gradle" | head -n 1)"
if [[ -z "$ANDROID_VERSION" || "$ANDROID_VERSION" != "$VERSION" ]]; then
    echo "Android versionName ($ANDROID_VERSION) does not match workspace version ($VERSION)" >&2
    exit 1
fi

TMP_ROOT="${TMPDIR:-/tmp/opencode}"
mkdir -p TMP_ROOT
WORK="$(mktemp -d "$TMP_ROOT/geodesic-release.XXXXXX")"
trap 'rm -rf "$WORK"' EXIT
STAGING="$WORK/output"
LINUX_NAME="geodesic-$VERSION-linux-x86_64"
LINUX_DIR="$WORK/$LINUX_NAME"
LINUX_ARCHIVE="$LINUX_NAME.tar.gz"
ANDROID_APK="geodesic-$VERSION-android-arm64.apk"
mkdir -- "$STAGING"

bash "$ROOT/scripts/package-linux.sh" "$LINUX_DIR"
tar -C "$LINUX_DIR" -czf "$STAGING/$LINUX_ARCHIVE" .

export ANDROID_HOME="${ANDROID_HOME:-$HOME/Android/Sdk}"
export ANDROID_NDK_ROOT="${ANDROID_NDK_ROOT:-$ANDROID_HOME/ndk/30.0.16248370}"
export JAVA_HOME="${JAVA_HOME:-/usr/lib/jvm/java-21-openjdk}"
ANDROID_BUILD_TOOLS="$ANDROID_HOME/build-tools/37.0.0"

if (( DEBUG_ANDROID == 1 )); then
    bash "$ROOT/scripts/android.sh" build
    APK="$ROOT/android/app/build/outputs/apk/debug/app-debug.apk"
    ANDROID_APK="geodesic-$VERSION-android-arm64-debug.apk"
else
    KEYSTORE="${ANDROID_KEYSTORE:-$HOME/.android/geodesic-release.jks}"
    for variable in ANDROID_KEY_ALIAS ANDROID_KEYSTORE_PASSWORD ANDROID_KEY_PASSWORD; do
        if [[ -z "${!variable:-}" ]]; then
            echo "$variable must be set for release signing" >&2
            exit 1
        fi
    done
    if [[ ! -f "$KEYSTORE" ]]; then
        echo "Android keystore not found: $KEYSTORE" >&2
        exit 1
    fi
    if [[ ! -x "$ANDROID_NDK_ROOT/toolchains/llvm/prebuilt/linux-x86_64/bin/llvm-strip" ]]; then
        echo "Android NDK llvm-strip not found under $ANDROID_NDK_ROOT" >&2
        exit 1
    fi
    for tool in "$ANDROID_BUILD_TOOLS/zipalign" "$ANDROID_BUILD_TOOLS/apksigner"; do
        if [[ ! -x "$tool" ]]; then
            echo "Android build tool not found: $tool" >&2
            exit 1
        fi
    done
    cargo ndk -t arm64-v8a -P 26 -o "$ROOT/android/app/src/main/jniLibs" \
        build -p geodesic_android --release --link-libcxx-shared
    "$ANDROID_NDK_ROOT/toolchains/llvm/prebuilt/linux-x86_64/bin/llvm-strip" \
        --strip-unneeded "$ROOT/android/app/src/main/jniLibs/arm64-v8a/libgeodesic_android.so"
    (
        cd "$ROOT/android"
        ./gradlew :app:assembleRelease --console=plain
    )
    UNSIGNED="$ROOT/android/app/build/outputs/apk/release/app-release-unsigned.apk"
    ALIGNED="$WORK/app-release-aligned.apk"
    APK="$WORK/app-release-signed.apk"
    if [[ ! -f "$UNSIGNED" ]]; then
        echo "Android build did not produce: $UNSIGNED" >&2
        exit 1
    fi
    "$ANDROID_BUILD_TOOLS/zipalign" -f -P 16 4 "$UNSIGNED" "$ALIGNED"
    "$ANDROID_BUILD_TOOLS/apksigner" sign \
        --ks "$KEYSTORE" \
        --ks-key-alias "$ANDROID_KEY_ALIAS" \
        --ks-pass env:ANDROID_KEYSTORE_PASSWORD \
        --key-pass env:ANDROID_KEY_PASSWORD \
        --out "$APK" "$ALIGNED"
    "$ANDROID_BUILD_TOOLS/apksigner" verify --verbose "$APK"
fi
if [[ ! -f "$APK" ]]; then
    echo "Android build did not produce: $APK" >&2
    exit 1
fi
cp -- "$APK" "$STAGING/$ANDROID_APK"

if (( DEBUG_ANDROID == 1 )); then
    ANDROID_SIGNING="debug"
else
    ANDROID_SIGNING="release via ${ANDROID_KEYSTORE:-$HOME/.android/geodesic-release.jks}"
fi
cat > "$STAGING/RELEASE-MANIFEST.txt" <<EOF
Geodesic $VERSION

Linux artifact: $LINUX_ARCHIVE
Android artifact: $ANDROID_APK
Android signing: $ANDROID_SIGNING

The Linux archive is an x86_64 filesystem tree rooted at /usr.
Install it with: sudo tar -xzf $LINUX_ARCHIVE -C /
EOF

(
    cd "$STAGING"
    sha256sum "$LINUX_ARCHIVE" "$ANDROID_APK" > SHA256SUMS
)

mkdir -p -- "$(dirname "$DEST")"
mv -- "$STAGING" "$DEST"
echo "Release artifacts created: $DEST"
find "$DEST" -maxdepth 1 -type f -printf '  %f (%s bytes)\n' | sort
