#!/usr/bin/env bash
# Run the complete desktop and Android quality gate.
set -euo pipefail

ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
ANDROID_DIR="$ROOT/android"
GRADLEW="$ANDROID_DIR/gradlew"

export JAVA_HOME="${JAVA_HOME:-/usr/lib/jvm/java-21-openjdk}"
export ANDROID_HOME="${ANDROID_HOME:-$HOME/Android/Sdk}"
export ANDROID_NDK_ROOT="${ANDROID_NDK_ROOT:-$ANDROID_HOME/ndk/30.0.16248370}"

require_command() {
    local command="$1"
    if ! command -v "$command" >/dev/null; then
        echo "missing required command: $command" >&2
        exit 1
    fi
}

require_directory() {
    local directory="$1"
    if [[ ! -d "$directory" ]]; then
        echo "missing required directory: $directory" >&2
        exit 1
    fi
}

require_executable() {
    local executable="$1"
    if [[ ! -x "$executable" ]]; then
        echo "missing required executable: $executable" >&2
        exit 1
    fi
}

require_command cargo
require_command cargo-clippy
require_command cargo-dylint
require_command cargo-ndk
require_command rustfmt
require_command mktemp
require_command tee
require_directory "$ROOT"
require_directory "$ANDROID_DIR"
require_directory "$JAVA_HOME"
require_executable "$JAVA_HOME/bin/java"
require_directory "$ANDROID_HOME"
require_directory "$ANDROID_NDK_ROOT"
require_executable "$GRADLEW"
if [[ ! -f "$ROOT/Cargo.toml" ]]; then
    echo "missing workspace manifest: $ROOT/Cargo.toml" >&2
    exit 1
fi

if ! LOG_DIR="$(mktemp -d "${TMPDIR:-/tmp/opencode}/geodesic-quality-gate.XXXXXX")"; then
    echo "unable to create a temporary quality-gate log directory" >&2
    exit 1
fi
cleanup() {
    rm -rf -- "$LOG_DIR"
}
trap cleanup EXIT

cd "$ROOT"

print_summary() {
    local log="$1"
    local line
    local emitted=0
    local test_summary

    while IFS= read -r line || [[ -n "$line" ]]; do
        if [[ "$line" =~ (^|[[:space:]])(warning|error)(:|[[:space:]]) ]]; then
            printf '%s\n' "$line"
            emitted=1
        fi
    done < "$log"

    test_summary="$(
        awk '
            /^test result:/ {
                suites++
                for (i = 1; i <= NF; i++) {
                    if ($i == "passed;" || $i == "failed;" || $i == "ignored;" ||
                        $i == "measured;") {
                        values[$i] += $(i - 1)
                    } else if ($i == "filtered") {
                        values["filtered;"] += $(i - 1)
                    }
                }
            }
            END {
                if (suites > 0) {
                    printf "test suites: %d; %d passed; %d failed; %d ignored; %d measured; %d filtered out\n",
                        suites, values["passed;"], values["failed;"], values["ignored;"],
                        values["measured;"], values["filtered;"]
                }
            }
        ' "$log"
    )"
    if [[ -n "$test_summary" ]]; then
        printf '%s\n' "$test_summary"
        emitted=1
    fi

    while IFS= read -r line || [[ -n "$line" ]]; do
        if [[ "$line" =~ (^|[[:space:]])(warning|error)(:|[[:space:]]) ]]; then
            continue
        fi
        if [[ "$line" =~ ^test[[:space:]]+result: ]]; then
            continue
        fi
        if [[ "$line" =~ [Ff]inished|[Tt]est[[:space:]]+result:|[[:digit:]]+[[:space:]]+(passed|failed|ignored|measured|tests?[[:space:]]+completed|filtered[[:space:]]+out)|BUILD[[:space:]]+(SUCCESSFUL|FAILED)|[[:digit:]]+[[:space:]]+actionable[[:space:]]+tasks?: ]]; then
            printf '%s\n' "$line"
            emitted=1
        fi
    done < "$log"

    if (( emitted == 0 )); then
        echo "completed (no warnings or key summary)"
    fi
}

run_phase() {
    local name="$1"
    local command_display="$2"
    local log="$LOG_DIR/phase-$PHASE_NUMBER.log"
    local status
    local warning_count
    local warnings_are_fatal=0
    local -a pipeline_status
    shift 2

    case "$name" in
        "Rust clippy"|"Rust dylint")
            warnings_are_fatal=1
            ;;
    esac

    printf '\n=== %s ===\n' "$name"
    if [[ "${QUALITY_GATE_VERBOSE:-0}" == 1 ]]; then
        set +e
        "$@" 2>&1 | tee "$log"
        pipeline_status=("${PIPESTATUS[@]}")
        set -e
        status="${pipeline_status[0]}"
        if (( status == 0 && pipeline_status[1] != 0 )); then
            status="${pipeline_status[1]}"
        fi
    else
        set +e
        "$@" >"$log" 2>&1
        status=$?
        set -e
    fi

    if (( status != 0 )); then
        printf '\n--- %s failed ---\n' "$name" >&2
        printf 'command: %s\n' "$command_display" >&2
        printf 'exit code: %s\n' "$status" >&2
        echo "full log:" >&2
        cat "$log" >&2
        return "$status"
    fi

    warning_count="$(grep -Ec '^[[:space:]]*warning:' "$log" || true)"
    if (( warnings_are_fatal == 1 && warning_count > 0 )); then
        if [[ "${QUALITY_GATE_VERBOSE:-0}" != 1 ]]; then
            print_summary "$log"
        fi
        printf '\n--- %s requires warning cleanup ---\n' "$name" >&2
        printf 'warning lines: %s\n' "$warning_count" >&2
        printf 'action: clean every warning, then rerun scripts/quality-gate.sh\n' >&2
        return 1
    fi

    if [[ "${QUALITY_GATE_VERBOSE:-0}" != 1 ]]; then
        print_summary "$log"
    fi
    PHASE_NUMBER=$((PHASE_NUMBER + 1))
}

PHASE_NUMBER=1

run_phase "Rust formatting" \
    "cargo fmt --all -- --check" \
    cargo fmt --all -- --check

run_phase "Rust clippy" \
    "cargo clippy --workspace --all-targets" \
    cargo clippy --workspace --all-targets

run_phase "Rust tests" \
    "cargo test --workspace" \
    cargo test --workspace

run_phase "Rust dylint" \
    "cargo dylint --all -- --all-targets" \
    cargo dylint --all -- --all-targets

run_gradle_tests() {
    (cd "$ANDROID_DIR" && "$GRADLEW" :app:testDebugUnitTest --console=plain)
}
run_phase "Android Java debug unit tests" \
    "(cd \"$ANDROID_DIR\" && \"$GRADLEW\" :app:testDebugUnitTest --console=plain)" \
    run_gradle_tests

run_phase "Android Rust check" \
    "cargo ndk -t arm64-v8a -P 26 check -p geodesic_android" \
    cargo ndk -t arm64-v8a -P 26 check -p geodesic_android
