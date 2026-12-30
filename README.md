# Geodesic

A dynamic geometry application in Rust, inspired by GeoGebra Classic 6. It pairs
a projective geometry kernel with a Bevy-rendered canvas and an egui interface,
and targets desktop and Android tablets.

## Status

The workspace is at version `0.1.2`. The desktop application is usable, and an
Android tablet build is available. The quality gate covers host-side Rust and
Android build checks; it does not replace physical-device testing or GPU visual
verification.

## Verification

Run `scripts/quality-gate.sh` for the complete automated gate:

- Rust formatting, Clippy, workspace tests, and Dylint.
- Android Java debug unit tests.
- Android Rust arm64/API 26 cross-compilation.

GPU capture tests are opt-in and require a display and a working GPU. The gate
does not verify Android device behavior, release packaging or signing, or the
redistribution rights for the external ETC archive.

## Features

- **Complex projective plane, real affine chart.** Geometry is stored in
  homogeneous complex coordinates. The canvas renders the real affine chart;
  valid complex objects stay visible in the algebra inspector instead of being
  dropped.
- **Automatic line trimming.** Infinite lines are drawn only over their visible
  span, clipped to the canvas, and hit-testing follows the trimmed span. The
  trimmed-away continuation can still be revealed on demand.
- **Mark system.** Automatic and explicit incidence and tangency marks are
  visible and editable in the Style panel, with persisted kinds and undo.
- **2D constructions.** Points, lines, segments, rays, vectors, circles,
  arcs, sectors, conics, polygons, intersections, midpoints, parallels,
  perpendiculars, bisectors, reflections, rotations, translations, dilations and
  incidence marks.
- **CLI and JSON automation.** `validate`, `import`, `render-svg`, `render-png`,
  `eval`, and `apply` support headless workflows. `eval` and `apply` also offer
  JSON output.
- **ETC triangle-center points.** ETC definitions can be evaluated as dependent
  points, including central and supported extraversion modes.
- **Remaining intersections and remaining tangents.** Stable remaining
  intersection slots and tangent candidates can be constructed and persisted.
- **Split-pane workspace and multi-tab documents.** Two panes can show open
  documents independently, with per-document editing state. Reorder tabs by
  dragging with a mouse or by long-pressing and dragging in touch mode; swiping
  the touch tab strip still scrolls it.
- **Frosted-glass UI.** The canvas remains visible beneath the desktop chrome,
  including the toolbar and side panels.
- **SVG and PNG export.** Deterministic SVG rendering works from an immutable
  `GeometrySnapshot`; the GUI and CLI can also rasterize the SVG to PNG.
- **MCP/JSON-RPC adapter** over the same command surface.
- **Versioned project documents.** S-expression format
  (`.geodesic.lisp`) with read-only `.ggb` import and a compatibility report.
- **Embedded Steel scripting**, restricted to registered geometry primitives.
- **Workspace recovery.** Supported file backends retain snapshots of
  documents with unsaved project edits or pending/invalid Lisp drafts and
  retain their file locations. Clean documents and undo/redo history are not
  included. Recovery is best effort and cannot guarantee preservation after
  process termination or power loss.
- **Conic tangency.** `TangentAtPoint` creates the polar tangent for a verified
  incident point; Tangency marks are persisted and editable in the style panel.
- **Unified polar construction.** A reference conic and target conic can produce
  an ordinary derived conic from polar lines or the corresponding pole locus.
  The result remains available to the normal conic, tangent, pole and
  intersection operations.
- **Canvas and theme polish.** Dark-theme weak text has higher contrast, and
  selection/tool halos are painted beneath the base object.
- **Android tablet port.** Touch canvas, two-finger pan and pinch, long-press
  context menu, touch tool HUD, Storage Access Framework file access, and
  system dark mode.
- **Optional touch-first UI.** The GUI's `mobile` feature selects touch-first
  layout and gestures independently of platform file, lifecycle, and IME
  adapters. Android enables it; desktop builds can enable it for testing.

Point-on-tangent parameters use the tangent's current orientation. Older
projects containing points attached to tangents may show those points at
different positions when opened; see
[`docs/agents/architecture.md`](docs/agents/architecture.md) for the convention.

## Workspace

| Crate | Responsibility |
| --- | --- |
| `geodesic_core` | Domain model, construction graph, evaluation, tolerances |
| `geodesic_desktop_shared` | Shared desktop library for the GUI and CLI |
| `geodesic_document` | Project model, styles, presets, captions |
| `geodesic_etc` | ETC triangle-center data and expression evaluation |
| `geodesic_presentation` | View geometry, axis labels, embedded math font |
| `geodesic_io` | S-expression persistence and `.ggb` import |
| `geodesic_lisp` | Steel scripting adapter and geometry primitives |
| `geodesic_svg` | Deterministic SVG rendering |
| `geodesic_cli` | Command-line interface and JSON automation |
| `geodesic_mcp` | MCP/JSON-RPC adapter |
| `geodesic_gui` | Bevy canvas and egui application |
| `geodesic_android` | Android cdylib entry point and platform services |

## Building

Requires a stable Rust toolchain (edition 2024).

```bash
cargo run -p geodesic_gui      # desktop application
cargo run -p geodesic_gui --features mobile # touch-first UI on desktop
cargo run -p geodesic_cli -- --help
cargo qfmt
cargo qcheck
cargo qtest
cargo qclippy
cargo qdylint                  # extra lints (dylint + perfectionist)
```

For ordinary local checks, use the project-local aliases `qfmt`, `qcheck`,
`qclippy`, `qtest`, and `qdylint`; `qtest` reduces Cargo progress output but
retains the test summary. The complete quality gate uses the underlying
commands to preserve warning and error capture.

### Android

The tablet build needs an Android SDK/NDK, `cargo-ndk`, and JDK 21.

```bash
scripts/android.sh build   # compile the cdylib and package the APK
scripts/android.sh run     # install and launch on a connected device
scripts/android.sh log     # filtered logcat
```

To create Linux and Android distribution artifacts together:

```bash
bash scripts/release.sh dist/geodesic-release
```

The Linux archive contains a standard `/usr` filesystem tree and can be
installed with `sudo tar -xzf geodesic-VERSION-linux-x86_64.tar.gz -C /`.

The destination must not already exist. The release script uses
`~/.android/geodesic-release.jks` by default; `ANDROID_KEYSTORE` overrides it.
Provide `ANDROID_KEY_ALIAS`, `ANDROID_KEYSTORE_PASSWORD`, and
`ANDROID_KEY_PASSWORD` through the environment, not in the repository.

See `docs/agents/maintenance.md` for toolchain paths, environment variables
and the manual commands.

The external ETC archive is included as derived data, but its redistribution
rights are not yet confirmed. The release workflow must not be treated as
redistribution approval.

## Documentation

- `AGENTS.md` - entry point for contributors and agents
- `docs/agents/domain.md` - domain glossary
- `docs/agents/product.md` - product decisions and scope
- `docs/agents/architecture.md` - crate boundaries and implementation order
- `docs/agents/quality.md` - quality gates
- `docs/agents/maintenance.md` - build, test, Android and release workflows
- `docs/releases/v0.1.2.md` - release notes and known limitations

## License and attribution

Geodesic is licensed under the GNU Affero General Public License, version 3
only (AGPL-3.0-only). See [`LICENSE`](LICENSE) for the full license text.
Releases up to v0.1.2 retain their original non-commercial notice; releases
after v0.1.2 are licensed under AGPL-3.0-only.

It is not affiliated with or endorsed by GeoGebra. No GeoGebra UI assets are
bundled. GeoGebra source code is used as an implementation reference under the
EUPL 1.2; see `AGENTS.md` for the rules on copying code and attributing assets.
