# Performance measurements

Run benchmarks and sampling alone: no Cargo, tests, other benchmarks, or other
profilers at the same time. Do not stop other people's processes. The Linux
runner waits for a five-second window with at least 97% aggregate CPU idle and
no known build or measurement processes. Its before/after process snapshots and
aggregate CPU counters cannot rule out short-lived interference. Record and
discard contaminated runs. Desktop compositing, CPU frequency and thermal state
remain possible sources of noise. Do not change kernel permissions, Cargo's
network settings, or the configured Rust compiler wrapper for these runs.

## Setup

Build first, before any measurement:

```bash
cargo build --release -p geodesic_cli --bin geodesic_cli \
  --example perf_stages --example perf_history_probe
cargo test --release -p geodesic_gui --lib --no-run
```

The last command prints the GUI test executable path. Set `GUI_TEST` to that
path. Make a fresh scratch directory and create the deterministic project data:

```bash
export WORKDIR="${TMPDIR:-/tmp}/geodesic-perf"
python scripts/performance/generate_inputs.py "$WORKDIR/inputs"
```

The generator refuses to overwrite existing fixtures. It produces the 750-side
polygon with 748 dependent vertices and the 5000-point grid described in the
measurement report.

## Timed stages

Use a new output prefix for every run; the runner refuses to overwrite its
`.stdout`, `.stderr`, `.json`, or `.profile` files. Output records include
wall time, child CPU time, Linux child peak RSS in KiB, estimated other CPU
time and process checks. Peak RSS covers the entire child process, including
startup and warmup; it is not a per-frame allocation measurement.

```bash
python scripts/performance/measure.py --output "$WORKDIR/points-load" -- \
  target/release/examples/perf_stages "$WORKDIR/inputs/points5000.geodesic.lisp" load 10
```

`perf_stages` supports `load`, `evaluate`, `save`, `apply`, `draw-snapshot`,
`export-svg`, and `raster-png`. Iteration zero is the sole warmup. For the
recorded baseline, `evaluate` used 30 measured iterations and the other stages
used 10. `raster-png` uses a scale of 0.02; do not substitute a large raster.
Initial project load, evaluation and SVG rendering happen before the timed
loop; `apply` undo happens after its timed interval. They all appear in a
whole-process profile.

The history attribution probe deliberately compares *different* undo semantics:

```bash
python scripts/performance/measure.py --output "$WORKDIR/history-individual" -- \
  target/release/examples/perf_history_probe 5000 individual
python scripts/performance/measure.py --output "$WORKDIR/history-batch" -- \
  target/release/examples/perf_history_probe 5000 batch
```

For the recorded five-sample run, wrap each probe in `repeat.py` so that the
runner checks the complete sequence as one process:

```bash
python scripts/performance/measure.py --output "$WORKDIR/history-five" -- \
  python scripts/performance/repeat.py --count 5 --json-output -- \
  target/release/examples/perf_history_probe 5000 individual
```

Repeat for `batch` with a fresh prefix. `individual` records 5000 undo units,
while `batch` records one; it is not an equivalent replacement. The measured
section excludes command generation and destruction.

The equality mode builds and clones 5000 individually added points before
timing one comparison. To reproduce the before/after comparison, make a
disposable copy of the full workspace including these scripts, and apply
`scripts/performance/history-equality-baseline.patch` inside that copy with
`patch -p1`. Build the example there, run the command below, then repeat with
the unpatched source and a different output prefix. Do not apply the patch to a
working directory containing changes you need to keep.

```bash
python scripts/performance/measure.py --output "$WORKDIR/history-equality" -- \
  python scripts/performance/repeat.py --count 5 --json-output -- \
  target/release/examples/perf_history_probe 5000 equality
```

The patch only removes the identical-compact-history fast path; it is not a
different user-facing operation. The before sample profile was symbolized
before its binary was rebuilt; preserve matching binaries outside the repository
when reproducing profiles.

The recorded process-level CLI measurement used the same repeat wrapper with
one warmup, five timed invocations and stdout discarded:

```bash
python scripts/performance/measure.py --output "$WORKDIR/cli-eval" -- \
  python scripts/performance/repeat.py --count 5 -- \
  target/release/geodesic_cli eval "$WORKDIR/inputs/points5000.geodesic.lisp"
```

For the real GUI recovery and frame experiment, run the ignored test binary
directly, once per pane count. It uses an in-memory recovery backend, warms up
30 frames, and reports 120 `frame_ns` values plus one `recovery_apply_ns`.
It measures the elapsed interval between Bevy `First` and `Last`, not GPU
completion time. `GEODESIC_PERF_FRAMES` and `GEODESIC_PERF_WARMUP` change the
measured-frame and warmup counts. Each frame also reports the persisted algebra
width, actual egui `PanelState.outer_rect` width, and the number of formula
shape-cache misses across test-process threads.
`GEODESIC_PERF_TRACE_CACHE=1` reports each thread's first typesetting miss.

```bash
GEODESIC_PERF_PROJECT="$WORKDIR/inputs/polygon750.geodesic.lisp" \
GEODESIC_PERF_PANES=1 \
python scripts/performance/measure.py --output "$WORKDIR/gui-one" -- \
  "$GUI_TEST" --ignored --exact performance_tests::measure_recovered_project_frames --nocapture
```

Repeat with `GEODESIC_PERF_PANES=2` and another output prefix. The test opens a
real desktop window and requires a working display and GPU. This does not
measure Android, GPU completion, or the time spent parsing a recovery file at
startup.

For the 5000-point investigation use three warmup frames and 40 measured frames:

```bash
GEODESIC_PERF_PROJECT="$WORKDIR/inputs/points5000.geodesic.lisp" \
GEODESIC_PERF_PANES=1 GEODESIC_PERF_WARMUP=3 GEODESIC_PERF_FRAMES=40 \
GEODESIC_PERF_TRACE_CACHE=1 \
python scripts/performance/measure.py --output "$WORKDIR/gui-points" -- \
  "$GUI_TEST" --ignored --exact performance_tests::measure_recovered_project_frames --nocapture
```

To reproduce the baseline, make a disposable copy of the complete current
workspace and run `patch -R -p1 < scripts/performance/gui-large-baseline.patch`
inside that copy. Build its GUI test executable and run the same command with
`GEODESIC_PERF_FRAMES=10`, a fresh output prefix, and that executable as
`GUI_TEST`. The reverse patch restores the pre-optimization production math and
algebra code while retaining the newer measurement harness. Baseline
`frame_typeset_misses` values are zero because the restored code does not update
the new counter; they are not evidence of cache hits. Never apply the patch to a
workspace containing changes you need to keep.

The previous side-panel width bug was fixed in `7b9cab6`. Verify
`frame_panel_width` over all measured frames rather than assuming the panel
remained stable; `frame_algebra_width` is the separate persisted value. Width
stability does not prove that all viewport or GPU conditions are identical.
The first visit to a formula still needs real layout. The test measures actual
desktop scheduling, but input interaction and visible undefined text are
separately exercised by the egui regression tests.

For the fixed-sidebar follow-up, the baseline patch was applied to an isolated
copy of `7b9cab6`, with the current `performance_tests.rs` copied into it.
The reverse patch applies cleanly without reverting the sidebar fix; check the
resulting source diff before using it with a different revision. Build the
copy with its own target directory and the same default wrapper and network,
then set `BASE_TEST` to its printed test executable. With fresh output prefixes,
the isolation and build commands used were:

```bash
mkdir -p "$WORKDIR/fixed-baseline"
git archive 7b9cab6 | tar -x -C "$WORKDIR/fixed-baseline"
cp crates/geodesic_gui/src/performance_tests.rs \
  "$WORKDIR/fixed-baseline/crates/geodesic_gui/src/performance_tests.rs"
patch -R -p1 -d "$WORKDIR/fixed-baseline" \
  -i "$PWD/scripts/performance/gui-large-baseline.patch"
cargo test --manifest-path "$WORKDIR/fixed-baseline/Cargo.toml" \
  --release -p geodesic_gui --lib --no-run
```

The four measurements then ran sequentially:

```bash
GEODESIC_PERF_PROJECT="$WORKDIR/inputs/points5000.geodesic.lisp" \
GEODESIC_PERF_PANES=1 GEODESIC_PERF_WARMUP=3 GEODESIC_PERF_FRAMES=40 \
GEODESIC_PERF_TRACE_CACHE=1 \
python scripts/performance/measure.py --wait-seconds 600 --output "$WORKDIR/fixed-points" -- \
  "$GUI_TEST" --ignored --exact performance_tests::measure_recovered_project_frames --nocapture

GEODESIC_PERF_PROJECT="$WORKDIR/inputs/polygon750.geodesic.lisp" \
GEODESIC_PERF_PANES=1 GEODESIC_PERF_WARMUP=30 GEODESIC_PERF_FRAMES=120 \
python scripts/performance/measure.py --wait-seconds 600 --output "$WORKDIR/fixed-polygon" -- \
  "$GUI_TEST" --ignored --exact performance_tests::measure_recovered_project_frames --nocapture

GEODESIC_PERF_PROJECT="$WORKDIR/inputs/points5000.geodesic.lisp" \
GEODESIC_PERF_PANES=1 GEODESIC_PERF_WARMUP=3 GEODESIC_PERF_FRAMES=10 \
python scripts/performance/measure.py --wait-seconds 600 --output "$WORKDIR/fixed-points-baseline" -- \
  "$BASE_TEST" --ignored --exact performance_tests::measure_recovered_project_frames --nocapture

GEODESIC_PERF_PROJECT="$WORKDIR/inputs/polygon750.geodesic.lisp" \
GEODESIC_PERF_PANES=1 GEODESIC_PERF_WARMUP=30 GEODESIC_PERF_FRAMES=120 \
python scripts/performance/measure.py --wait-seconds 600 --output "$WORKDIR/fixed-polygon-baseline" -- \
  "$BASE_TEST" --ignored --exact performance_tests::measure_recovered_project_frames --nocapture
```

See the [fixed-sidebar results](../../docs/performance/2026-12-25-fixed-sidebar.md)
for individual frames, environment, and comparison limitations.

The shared recovery systems can also be measured without a display. The test
uses a newly created scratch file and refuses to overwrite an existing path.
It drives the actual shared auto-save and recovery-load systems using a test
file backend, with one warmup and ten timed iterations. It clears the previous
prompt before timing each read, checks every write and verifies the final
serialized round trip. Use another output prefix for the second fixture:

```bash
GEODESIC_PERF_PROJECT="$WORKDIR/inputs/points5000.geodesic.lisp" \
GEODESIC_PERF_RECOVERY="$WORKDIR/recovery-scratch.lisp" \
python scripts/performance/measure.py --output "$WORKDIR/recovery-points" -- \
  "$GUI_TEST" --ignored --exact recovery_performance_tests::measure_recovery_file_round_trip --nocapture
```

This test uses ordinary `fs::read` and `fs::write` without `fsync`, not the
Android backend. Filesystem cache, storage type and Bevy scheduling are part of
the measurement. It does not represent durable writes, Android lifecycle, a
device's storage or GPU performance.

## Sampling

The following uses an installed gperftools profiler without `perf_event`:

```bash
python scripts/performance/measure.py --output "$WORKDIR/points-profile" \
  --profiler /usr/lib/libprofiler.so -- \
  target/release/examples/perf_stages "$WORKDIR/inputs/points5000.geodesic.lisp" load 3
python scripts/performance/symbolize.py target/release/examples/perf_stages \
  "$WORKDIR/points-profile.profile"
```

Profile a single target process directly. Do not put `repeat.py`, a shell, or
another process-spawning wrapper after `--profiler`: its children inherit the
profiler and would violate the single-profiler condition. The history equality
profile was collected from a baseline build as follows:

```bash
CPUPROFILE_FREQUENCY=1000 \
python scripts/performance/measure.py --output "$WORKDIR/history-equality-profile" \
  --profiler /usr/lib/libprofiler.so -- \
  target/release/examples/perf_history_probe 5000 equality
python scripts/performance/symbolize.py target/release/examples/perf_history_probe \
  "$WORKDIR/history-equality-profile.profile"
```

To sample the recovery test at 1000 Hz:

```bash
CPUPROFILE_FREQUENCY=1000 \
GEODESIC_PERF_PROJECT="$WORKDIR/inputs/polygon750.geodesic.lisp" \
GEODESIC_PERF_RECOVERY="$WORKDIR/recovery-profile-scratch.lisp" \
python scripts/performance/measure.py --output "$WORKDIR/recovery-profile" \
  --profiler /usr/lib/libprofiler.so -- \
  "$GUI_TEST" --ignored --exact recovery_performance_tests::measure_recovery_file_round_trip --nocapture
```

Use the installed `libprofiler.so` location on the host. The symbolizer uses
`go tool pprof -raw`, `readelf`, and `llvm-symbolizer`; it corrects each ELF
executable segment's virtual-address/file-offset difference. Retain the exact
matching unstripped executable outside the repository until analysis is done:
rebuilding it invalidates address-to-symbol attribution. Profiles cover the
whole process, including setup. Missing or stripped libraries and dynamically
generated code can remain unresolved. Never put raw profiles or binaries into
the repository.

See [the recorded investigation](../../docs/performance/2026-12-24.md) for
workloads, results, attribution and limitations.
