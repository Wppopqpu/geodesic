#!/usr/bin/env bash
set -euo pipefail

rustc="$1"
shift
crate_name=
crate_type=
previous=
for argument in "$@"; do
    case "$previous" in
        --crate-name) crate_name="$argument" ;;
        --crate-type) crate_type="$argument" ;;
    esac
    previous="$argument"
done

if [[ "$crate_type" == bin && ( "$crate_name" == geodesic_gui || "$crate_name" == geodesic_cli ) ]]; then
    exec "$rustc" "$@" -C prefer-dynamic
fi
exec "$rustc" "$@"
