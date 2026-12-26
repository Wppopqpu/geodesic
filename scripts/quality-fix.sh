#!/usr/bin/env bash
# Apply machine-applicable Rust formatting and lint suggestions.
set -euo pipefail

ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
VERIFY=0

case "${1:-}" in
    "")
        ;;
    --verify)
        VERIFY=1
        ;;
    *)
        echo "usage: $0 [--verify]" >&2
        exit 2
        ;;
esac

cd "$ROOT"

echo "Applying rustfmt..."
cargo fmt --all

echo "Applying Clippy suggestions..."
cargo clippy --fix --workspace --all-targets --allow-dirty --allow-staged

echo "Reformatting after Clippy fixes..."
cargo fmt --all

echo "Applying Dylint suggestions..."
cargo dylint --all --fix -- --all-targets --allow-dirty --allow-staged

echo "Reformatting after Dylint fixes..."
cargo fmt --all

git diff --check

echo
echo "Automatic fixes applied. Review the working tree:"
git status --short

if (( VERIFY == 1 )); then
    echo
    echo "Running the complete quality gate..."
    "$ROOT/scripts/quality-gate.sh"
fi
