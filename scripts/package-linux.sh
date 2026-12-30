#!/usr/bin/env bash
# Build a Linux filesystem tree without overwriting existing files.
set -euo pipefail

ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
if [[ $# -ne 1 ]]; then
    echo "usage: bash scripts/package-linux.sh NEW_DIRECTORY" >&2
    exit 2
fi
if [[ "$(uname -s)" != Linux ]]; then
    echo "Linux packaging requires a Linux host" >&2
    exit 1
fi
if [[ ${CARGO_BUILD_TARGET+x} ]]; then
    echo "CARGO_BUILD_TARGET is not supported by Linux desktop packaging" >&2
    exit 1
fi
if [[ ${RUSTC_WORKSPACE_WRAPPER+x} ]]; then
    echo "RUSTC_WORKSPACE_WRAPPER is not supported by Linux desktop packaging" >&2
    exit 1
fi
for tool in cargo rustc readelf patchelf ldd python3 realpath; do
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
export CARGO_TARGET_DIR="$(realpath -m -- "${CARGO_TARGET_DIR:-$ROOT/target}")"
export LC_ALL=C
BUILD="$CARGO_TARGET_DIR/release"
GUI="$BUILD/geodesic_gui"
CLI="$BUILD/geodesic_cli"
SHARED="$BUILD/libgeodesic_desktop_shared.so"
messages="$(RUSTC_WORKSPACE_WRAPPER="$ROOT/scripts/rustc-linux-package.sh" \
    cargo build --locked --release --message-format=json-render-diagnostics \
    -p geodesic_gui -p geodesic_cli)"
artifacts="$(printf '%s\n' "$messages" | python3 -c '
import json
import os
import sys

found = {}
for line in sys.stdin:
    try:
        message = json.loads(line)
    except json.JSONDecodeError:
        print(line, end="", file=sys.stderr)
        continue
    if message.get("reason") == "compiler-message":
        rendered = message["message"].get("rendered")
        if rendered:
            print(rendered, end="", file=sys.stderr)
    if message.get("reason") != "compiler-artifact":
        continue
    target = message["target"]
    name = target["name"]
    if name in ("geodesic_gui", "geodesic_cli") and "bin" in target["kind"]:
        found[name] = message["executable"]
    elif name == "geodesic_desktop_shared":
        for filename in message["filenames"]:
            if os.path.basename(filename) == "libgeodesic_desktop_shared.so":
                found[name] = filename
names = ("geodesic_gui", "geodesic_cli", "geodesic_desktop_shared")
if any(not found.get(name) for name in names):
    sys.exit("Cargo did not report all desktop build artifacts")
print(*(found[name] for name in names), sep="\n")
')"
mapfile -t reported <<< "$artifacts"
if [[ "${reported[0]}" != "$GUI" || "${reported[1]}" != "$CLI" || "${reported[2]}" != "$SHARED" ]]; then
    echo "Cargo built for a non-default target; Linux desktop packaging requires the host target" >&2
    exit 1
fi
for file in "$GUI" "$CLI" "$SHARED"; do
    if [[ ! -f "$file" ]]; then
        echo "missing build artifact: $file" >&2
        exit 1
    fi
done
for file in "$GUI" "$CLI"; do
    if ! readelf -d "$file" | grep -Fq 'Shared library: [libgeodesic_desktop_shared.so]'; then
        echo "missing shared business-library dependency: $file" >&2
        exit 1
    fi
done

mapfile -t STD_LIBS < <(
    for file in "$GUI" "$CLI" "$SHARED"; do
        readelf -d "$file"
    done | sed -n 's/.*Shared library: \[\(libstd-[^]]*\.so\)\].*/\1/p' | sort -u
)
if [[ ${#STD_LIBS[@]} -ne 1 ]]; then
    echo "expected exactly one Rust standard-library dylib, found ${#STD_LIBS[@]}" >&2
    exit 1
fi
STD_DIR="$("${RUSTC:-rustc}" --print target-libdir)"
STD="$STD_DIR/${STD_LIBS[0]}"
if [[ ! -f "$STD" ]]; then
    echo "matching Rust standard-library dylib not found: $STD" >&2
    exit 1
fi

BIN_DIR="$DEST/usr/bin"
LIB_DIR="$DEST/usr/lib/geodesic"
DATA_DIR="$DEST/usr/share/geodesic/assets"
LICENSE_DIR="$DEST/usr/share/licenses/geodesic"
ICON_DIR="$DEST/usr/share/icons/hicolor/scalable/apps"
DESKTOP_DIR="$DEST/usr/share/applications"
mkdir -p -- "$BIN_DIR" "$LIB_DIR" "$DATA_DIR" "$LICENSE_DIR" "$ICON_DIR" "$DESKTOP_DIR"
cp -- "$GUI" "$CLI" "$BIN_DIR/"
cp -- "$SHARED" "$STD" "$LIB_DIR/"
cp -a -- "$ROOT/assets/." "$DATA_DIR/"
cp -- "$ROOT/LICENSE" "$LICENSE_DIR/LICENSE"
cp -- "$ROOT/packaging/linux/geodesic.desktop" \
    "$DESKTOP_DIR/geodesic.desktop"
env LD_LIBRARY_PATH="$BUILD:$("${RUSTC:-rustc}" --print target-libdir)" \
    "$CLI" render-svg "$ROOT/assets/main.geodesic.lisp" \
    --output "$ICON_DIR/geodesic.svg" >/dev/null
if command -v desktop-file-validate >/dev/null; then
    desktop-file-validate "$DESKTOP_DIR/geodesic.desktop"
fi
for name in geodesic_gui geodesic_cli; do
    patchelf --set-rpath '$ORIGIN/../lib/geodesic' "$BIN_DIR/$name"
done
patchelf --set-rpath '$ORIGIN' "$LIB_DIR/libgeodesic_desktop_shared.so"
for file in \
    "$BIN_DIR/geodesic_gui" \
    "$BIN_DIR/geodesic_cli" \
    "$LIB_DIR/libgeodesic_desktop_shared.so"; do
    if ! dependencies="$(env -u LD_LIBRARY_PATH -u LD_PRELOAD ldd "$file")" ||
        [[ "$dependencies" == *"not found"* ]]; then
        echo "unresolved dependencies for $file:" >&2
        echo "$dependencies" >&2
        exit 1
    fi
done
echo "Linux filesystem tree created: $DEST"
