# Fixed-sidebar desktop measurements

## Scope and environment

These measurements follow sidebar fix `7b9cab6` and use the same real
Bevy/egui desktop application and generated inputs as the earlier
[investigation](2026-12-24.md). They were taken on December 24-25, 2026 in
UTC+08 (December 24 UTC): Arch Linux, kernel `7.3.10-zen1-1-zen`, Intel
i5-7500, 15.5 GiB RAM, NVIDIA GTX 1050 Ti with Vulkan driver 580.196.11,
rustc 1.99.1 and LLVM 23.1.1. The local `lsfg-vk` layer logged its existing
invalid-profile warning; the application ran. Both builds used the default
Rust wrapper and network configuration.

`points5000` has 5000 independent points. `polygon750` has 751 construction
definitions: two free points, a 750-sided regular polygon, and 748 generated
vertices. Each used one canvas pane and an expanded algebra panel. The probe
records the actual egui `PanelState.outer_rect.width()` after each measured
frame, as well as the persisted `GuiState` width. It measures elapsed time
between Bevy `First` and `Last`, not GPU completion or a display refresh.

The baseline is not the earlier drifting-sidebar measurement. A disposable
source copy of `7b9cab6` received the exact same measurement probe and the
reverse of `scripts/performance/gui-large-baseline.patch`; its release build
and target directory stayed in the disposable copy. A direct source diff
confirmed that the sidebar fix remained intact. The reverse patch removes the
large-list rectangle cache and offscreen formula-painting changes, and removes
their test-module registration; it leaves the earlier 2048-entry shape cache.
The baseline and current builds are in different directories and were measured
in separate processes; they are not simultaneous or randomized trials. No
other product code was changed. The baseline probe's shape-cache-miss counter
is not instrumented and its zero values must not be interpreted as cache hits.

## Results

Medians and ranges are milliseconds. RSS is Linux child peak RSS in KiB for the
whole process, including startup and warmup.

| Input and build | Warmup | Measured | Median | Min-max | Peak RSS |
| --- | ---: | ---: | ---: | ---: | ---: |
| points5000, baseline | 3 | 10 | 5982.600 | 5933.487-6013.522 | 1021072 |
| points5000, current, first 10 | 3 | 10 | 17.380 | 15.808-21.754 | 471656 |
| points5000, current, all | 3 | 40 | 17.104 | 15.808-21.754 | 471656 |
| polygon750, baseline | 30 | 120 | 27.437 | 26.730-32.846 | 641116 |
| polygon750, current | 30 | 120 | 5.318 | 4.984-7.419 | 495324 |

All 290 measured frames had actual panel width exactly 220 egui points;
persisted width was also 220. This establishes stability of those measured
widths after warmup, not identical GPU, window-system, or entire viewport
state. Every timed frame, its actual and persisted widths, and the probe's
miss counter are preserved as text in
[`fixed-sidebar-2026-12-24/`](fixed-sidebar-2026-12-24/). The current
points5000 process was traced for first typesetting thread IDs; this test-only
instrumentation was not enabled for the baseline, though the counter exists
in the identical harness on both builds.

## Exclusivity and limitations

Each process ran alone after the runner observed a five-second interval at
least 97% CPU idle and no process matching its configured Cargo, compiler,
Dylint, perf, CLI, or GUI name checks. The four runs were sequential, and
postchecks found no listed conflicts. The runner cannot exclude a short
external process, other process names, or attribute all other CPU use:

| Run | Precheck idle | Wall s | Target CPU s | Other CPU estimate s |
| --- | ---: | ---: | ---: | ---: |
| points5000 current | 97.40% | 46.704 | 7.856 | 2.974 |
| polygon750 current | 98.96% | 147.948 | 4.096 | 7.524 |
| points5000 baseline | 97.40% | 78.554 | 78.616 | 4.074 |
| polygon750 baseline | 97.76% | 149.001 | 8.625 | 5.925 |

Before the baseline runs, `free -h` reported about 9.9 GiB available RAM, but
4.0 GiB of swap was almost entirely in use; this was not measured immediately
before the current runs and may affect comparisons. The large difference
between process wall and target CPU time, especially in the 120-frame runs,
was not attributed; time outside `First`-to-`Last` is not captured by the frame
measurement. These samples do not establish display frame rate, GPU completion,
Android performance, physical touchscreen behavior, or performance of other
projects. No GPU or Android-device timing was performed.

The earlier drifting-sidebar figures remain historical evidence, not a
fixed-layout comparison. No new profile was collected in this follow-up; its
numbers do not independently prove the hotspot of the earlier profile. Exact
commands and how to reconstruct the isolated baseline are in the
[performance README](../../scripts/performance/README.md).

## Verification

After the measurements, the default-environment quality gates ran serially:
`cargo fmt --check`, `cargo clippy --workspace --all-targets`,
`cargo test --workspace`, and `cargo dylint --all -- --all-targets`. All
passed; Clippy and Dylint emitted no warnings. The workspace test run reported
738 passed, zero failed, and seven ignored across 36 suites. The four ignored
real-window benchmark invocations above were run separately before these gates.
