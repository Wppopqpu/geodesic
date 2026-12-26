#!/usr/bin/env bash
# Build the Linux and Android distribution artifacts for one source version.
set -euo pipefail

ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"

usage() {
    echo "usage: bash scripts/release.sh NEW_DIRECTORY"
    echo
    echo "Creates a Linux x86_64 tarball, an arm64 debug APK, and SHA256SUMS."
}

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
for tool in cargo python3 tar sha256sum realpath mktemp; do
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
WORK="$(mktemp -d "$TMP_ROOT/geodesic-release.XXXXXX")"
trap 'rm -rf "$WORK"' EXIT
STAGING="$WORK/output"
LINUX_NAME="geodesic-$VERSION-linux-x86_64"
LINUX_DIR="$WORK/$LINUX_NAME"
LINUX_ARCHIVE="$LINUX_NAME.tar.gz"
ANDROID_APK="geodesic-$VERSION-android-arm64-debug.apk"
mkdir -- "$STAGING"

bash "$ROOT/scripts/package-linux.sh" "$LINUX_DIR"
tar -C "$WORK" -czf "$STAGING/$LINUX_ARCHIVE" "$LINUX_NAME"

bash "$ROOT/scripts/android.sh" build
APK="$ROOT/android/app/build/outputs/apk/debug/app-debug.apk"
if [[ ! -f "$APK" ]]; then
    echo "Android build did not produce: $APK" >&2
    exit 1
fi
cp -- "$APK" "$STAGING/$ANDROID_APK"

cat > "$STAGING/RELEASE-MANIFEST.txt" <<EOF
Geodesic $VERSION

Linux artifact: $LINUX_ARCHIVE
Android artifact: $ANDROID_APK
Android signing: debug

The Linux archive is a relocatable x86_64 desktop directory.
The Android artifact is debug-signed because release signing is not configured.
EOF

(
    cd "$STAGING"
    sha256sum "$LINUX_ARCHIVE" "$ANDROID_APK" > SHA256SUMS
)

mkdir -p -- "$(dirname "$DEST")"
mv -- "$STAGING" "$DEST"
echo "Release artifacts created: $DEST"
find "$DEST" -maxdepth 1 -type f -printf '  %f (%s bytes)\n' | sort
