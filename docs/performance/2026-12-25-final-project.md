# Final project performance measurements

Date: 2026-12-25 (UTC+08)
Source revision: `5bc55bc00f872f973644d12b13a9a02cb02f18a0`

This is the final project-wide performance remeasurement after the quality
gate. No production source was changed for this run.

## Environment and method

The measurements ran on Arch Linux rolling with kernel
`7.3.10-zen1-1-zen`, an Intel Core i5-7500 (4 logical CPUs), 15.5 GiB RAM,
and an NVIDIA GeForce GTX 1050 Ti using driver `580.196.11` and Vulkan.
Rust was `rustc 1.99.1` with LLVM `23.1.1`; Cargo was `1.99.1`.
At environment capture, 4.0 GiB swap was almost entirely used. The GUI
process logs identify the same host and Vulkan adapter.

The setup environment showed both `RUSTC_WRAPPER` and `CARGO_NET_OFFLINE`
unset. No wrapper, network, kernel permission, or process configuration was
changed. The commands used were:

```bash
cargo build --release -p geodesic_cli --bin geodesic_cli \
  --example perf_stages --example perf_history_probe
cargo test --release -p geodesic_gui --lib --no-run
python scripts/performance/generate_inputs.py \
  /tmp/opencode/geodesic-perf-final-2026-12-25/inputs
```

The first two commands exited `0`; fixture generation exited `0`. The fresh
fixtures were:

| Fixture | Contents | Size |
| --- | --- | ---: |
| `polygon750.geodesic.lisp` | 2 free points, a 750-sided regular polygon and 748 dependent vertices | 28,292 bytes |
| `points5000.geodesic.lisp` | 5,000 independent grid points | 107,404 bytes |

Every measurement used `scripts/performance/measure.py` with a fresh output
prefix and `--wait-seconds 600`. The runner waited for a five-second window
with at least 97% aggregate CPU idle and no configured build or measurement
conflict. No `perf` or gperftools profiler was used: the recorded metrics are
the README-supported wall time, child CPU time and Linux child peak RSS.
Core stages used one warmup and 10 measured iterations, except `evaluate`
which used 30. PNG raster used the required scale `0.02`. The history and CLI
wrappers used one warmup and five measured invocations. Recovery used one
warmup and 10 measured iterations. GUI points used 3 warmup and 40 measured
frames; GUI polygon used 30 warmup and 120 measured frames.

The raw JSON, stdout, stderr and runner logs are in
[`2026-12-25-final-project/`](2026-12-25-final-project/). The exact expanded
commands are preserved in
[`measurements.log`](2026-12-25-final-project/measurements.log); the setup
output is in
[`release-setup.log`](2026-12-25-final-project/release-setup.log).

## Core stage results

Times are milliseconds. Each range is minimum to maximum among timed
iterations, excluding the warmup. RSS is the runner's Linux child peak RSS in
KiB for the whole process, including setup and warmup.

| Input | Stage | Samples | Median | Range | Peak RSS KiB |
| --- | --- | ---: | ---: | ---: | ---: |
| polygon750 | load | 10 | 73.038 | 72.618-75.394 | 186,100 |
| polygon750 | evaluate | 30 | 0.588 | 0.565-0.631 | 96,000 |
| polygon750 | save | 10 | 0.457 | 0.440-0.541 | 95,912 |
| polygon750 | apply | 10 | 0.003 | 0.003-0.004 | 96,064 |
| polygon750 | draw snapshot | 10 | 0.754 | 0.726-0.786 | 96,100 |
| polygon750 | export SVG | 10 | 1.567 | 1.529-1.638 | 95,928 |
| polygon750 | raster PNG at scale 0.02 | 10 | 10.258 | 10.056-10.636 | 100,312 |
| points5000 | load | 10 | 62.013 | 61.332-62.552 | 17,256 |
| points5000 | evaluate | 30 | 4.034 | 3.914-4.275 | 17,296 |
| points5000 | save | 10 | 2.775 | 2.689-2.949 | 17,192 |
| points5000 | apply | 10 | 0.022 | 0.022-0.023 | 17,148 |
| points5000 | draw snapshot | 10 | 2.147 | 2.109-2.253 | 17,264 |
| points5000 | export SVG | 10 | 7.783 | 7.644-7.968 | 17,260 |
| points5000 | raster PNG at scale 0.02 | 10 | 21.654 | 21.097-23.977 | 19,072 |

`perf_stages` includes project setup in the process-level RSS and runner
metrics, but its reported stage values are the timed operation only. Initial
load, evaluation and SVG setup, and apply undo behavior remain outside the
individual stage interval as documented by the README.

## CLI and history results

| Workload | Samples | Median | Range | Peak RSS KiB | Semantics |
| --- | ---: | ---: | ---: | ---: | --- |
| CLI `eval` on points5000 | 5 | 69.791 ms | 67.121-70.286 ms | 17,080 | Whole process invocation including startup, load, evaluation and output |
| History `individual`, 5,000 points | 5 | 56.031 ms | 53.330-56.336 ms | 17,256 | 5,000 undo units |
| History `batch`, 5,000 points | 5 | 52.075 ms | 50.189-52.364 ms | 17,120 | 1 undo unit |

The individual and batch history measurements are intentionally not
equivalent user operations. The batch result must not be treated as a
semantics-preserving replacement for 5,000 individual undo units.

## Recovery round-trip results

Recovery uses the real shared autosave and recovery-load systems with the
documented temporary desktop file backend. Times are milliseconds, excluding
the warmup. RSS is process-level peak RSS.

| Input | Samples | Write median | Write range | Read and parse median | Read and parse range | Peak RSS KiB |
| --- | ---: | ---: | --- | ---: | --- | ---: |
| points5000 | 10 | 3.960 | 3.559-4.442 | 64.128 | 60.053-66.554 | 78,368 |
| polygon750 | 10 | 0.908 | 0.798-0.995 | 47.437 | 47.165-106.945 | 430,976 |

The test verified each write and the final serialized round trip. It uses
ordinary `fs::read` and `fs::write` without `fsync`; it is not Android
persistence, durable-storage latency, or a device measurement.

## Desktop GUI results

GUI frame times are milliseconds between Bevy `First` and `Last`. They are
not GPU completion times or display-refresh measurements. RSS covers the
whole test process, including startup, recovery application and warmup.
`recovery_apply` is the one reported recovery application interval.

| Input | Panes | Frames | Median | Range | Peak RSS KiB | Recovery apply | Panel width | Algebra width | Max frame typeset misses |
| --- | ---: | ---: | ---: | --- | ---: | ---: | --- | --- | ---: |
| points5000 | 1 | 40 | 38.221 | 36.317-66.906 | 510,428 | 0.005 ms | 220.0-220.0 | 220.0-220.0 | 29 |
| points5000 | 2 | 40 | 17.886 | 16.786-45.171 | 474,280 | 0.004 ms | 220.0-220.0 | 220.0-220.0 | 29 |
| polygon750 | 1 | 120 | 8.793 | 7.891-10.128 | 503,588 | 0.005 ms | 220.0-220.0 | 220.0-220.0 | 0 |
| polygon750 | 2 | 120 | 5.386 | 4.899-6.880 | 506,892 | 0.005 ms | 220.0-220.0 | 220.0-220.0 | 0 |

All 320 GUI frames reported a panel width of exactly 220 egui points and a
persisted algebra width of exactly 220. This establishes width stability for
these runs only. The points runs had one frame with 29 typesetting misses;
the remaining frames reported zero.

The GUI test opened real desktop windows and used the detected NVIDIA Vulkan
adapter. Its stderr contains the existing `lsfg-vk` invalid-profile warning,
followed by successful Bevy adapter and GPU preprocessing initialization.
This warning did not change the exit status. The measurements do not cover
Android, a physical device, touch hardware, GPU completion, or time spent
parsing a recovery file at startup.

## Command status and isolation

All commands below exited `0`:

| Command or output prefix | Exit |
| --- | ---: |
| release `cargo build` | 0 |
| release GUI `cargo test --no-run` | 0 |
| fixture generation | 0 |
| `polygon750-load`, `polygon750-evaluate`, `polygon750-save`, `polygon750-apply` | 0 |
| `polygon750-draw-snapshot`, `polygon750-export-svg`, `polygon750-raster-png` | 0 |
| `points5000-load`, `points5000-evaluate`, `points5000-save`, `points5000-apply` | 0 |
| `points5000-draw-snapshot`, `points5000-export-svg`, `points5000-raster-png` | 0 |
| `cli-eval` | 0 |
| `history-individual` | 0 |
| `history-batch` | 0 |
| `recovery-points5000` | 0 |
| `recovery-polygon750` | 0 |
| `gui-points5000-1-pane` | 0 |
| `gui-points5000-2-pane` | 0 |
| `gui-polygon750-1-pane` | 0 |
| `gui-polygon750-2-pane` | 0 |

The runner reported `post_conflicts: []` for every measurement. It did not
detect a configured Cargo, rustc, benchmark, profiler, CLI or GUI conflict,
and no process was stopped. Two initial quiet-window checks were below the
97% threshold (96.714% and 96.816%); the runner waited and did not start a
child during either check. No measured sample was discarded. The runner's
process-name and aggregate CPU checks cannot exclude short-lived interference
from unlisted processes. Nonzero `other_busy_seconds_estimate` values are
therefore retained as diagnostics rather than silently treated as
contamination.

## Comparison with recorded baselines

The fixtures, stage iteration policy, five-second 97%-idle runner policy and
PNG scale match the recorded investigation in
[`2026-12-24.md`](2026-12-24.md). The following is a direct directional
comparison with that report's original stage table, in milliseconds:

| Input | Stage | Recorded reference median | Final median |
| --- | --- | ---: | ---: |
| polygon750 | load | 70.508 | 73.038 |
| polygon750 | evaluate | 0.571 | 0.588 |
| polygon750 | save | 0.447 | 0.457 |
| polygon750 | apply | 0.085 | 0.003 |
| polygon750 | draw snapshot | 0.760 | 0.754 |
| polygon750 | export SVG | 2.895 | 1.567 |
| polygon750 | raster PNG | 10.127 | 10.258 |
| points5000 | load | 2,793.169 | 62.013 |
| points5000 | evaluate | 4.436 | 4.034 |
| points5000 | save | 3.001 | 2.775 |
| points5000 | apply | 0.733 | 0.022 |
| points5000 | draw snapshot | 2.170 | 2.147 |
| points5000 | export SVG | 130.241 | 7.783 |
| points5000 | raster PNG | 21.161 | 21.654 |

The references were collected at an earlier source state in separate
processes, not as randomized paired trials with this run. The machine is the
same documented host, but cache, thermal state, swap pressure, desktop
composition and other short-lived load were not controlled identically.
The recorded report also contains later after-change values for selected
workloads, including history and SVG; those values are historical evidence,
not a new controlled baseline for this final run. The comparison therefore
shows workload and order-of-magnitude context, not a statistically supported
claim of a new optimization or regression. No optimization is proposed from
these measurements alone.
