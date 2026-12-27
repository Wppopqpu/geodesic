# Geodesic

A non-commercial dynamic geometry application in Rust, inspired by GeoGebra
Classic 6. It pairs a projective geometry kernel with a Bevy-rendered canvas and
an egui interface, and targets desktop and Android tablets.

## Status

First release (`0.1.0`). The desktop application is usable and the Android
tablet build passes the host-side Rust and Java checks. The release quality gate
passes, but physical-device behavior and GPU completion remain outside the
automated checks.

## Release verification

The first release passed `scripts/quality-gate.sh`:

- Rust formatting, Clippy and Dylint checks passed.
- 38 Rust test suites passed: `915 passed, 0 failed, 8 ignored`.
- Android Java debug unit tests passed.
- Android Rust arm64/API 26 cross-compilation passed.

These checks do not replace Android physical-device testing, GPU visual
verification, release APK signing verification, or confirmation of the
redistribution rights for the embedded ETC archive.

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
- **Full 2D construction set.** Points, lines, segments, rays, vectors, circles,
  arcs, sectors, conics, polygons, intersections, midpoints, parallels,
  perpendiculars, bisectors, reflections, rotations, translations, dilations and
  incidence marks.
- **CLI and JSON automation.** `validate`, `import`, `render-svg` and
  structured `eval` share the same validated command surface and support
  human-readable or JSON output.
- **ETC triangle-center points.** ETC definitions can be evaluated as dependent
  points, including central and supported extraversion modes.
- **Remaining intersections and remaining tangents.** Stable remaining
  intersection slots and tangent candidates can be constructed and persisted.
- **Split-pane workspace and multi-tab documents.** Two panes can show open
  documents independently, with document tabs and per-document editing state.
- **Frosted-glass UI.** The canvas remains visible beneath the desktop chrome,
  including the toolbar and side panels.
- **Deterministic SVG.** The renderer works from an immutable `GeometrySnapshot`
  and is shared by the canvas preview, the CLI and export.
- **MCP/JSON-RPC adapter** over the same command surface.
- **Versioned project documents.** S-expression format
  (`.geodesic.lisp`) with read-only `.ggb` import and a compatibility report.
- **Embedded Steel scripting**, restricted to registered geometry primitives.
- **Recovery v2.** Recovery snapshots include only documents with unsaved project
  edits or pending/invalid Lisp drafts, retain desktop paths or Android URIs, and
  restore ordinary Save to the retained location. Clean documents are omitted.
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

## Workspace

| Crate | Responsibility |
| --- | --- |
| `geodesic_core` | Domain model, construction graph, evaluation, tolerances |
| `geodesic_document` | Project model, styles, presets, captions |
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
cargo run -p geodesic_cli -- --help
cargo qtest
cargo qclippy
cargo qdylint                       # extra lints (dylint + perfectionist)
```

For ordinary local checks, use the project-local aliases `qfmt`, `qcheck`,
`qclippy`, `qtest`, and `qdylint`; `qtest` reduces Cargo progress output but
retains the test summary. The complete quality gate uses the underlying
commands to preserve warning and error capture.

### Android

The tablet build needs an Android SDK/NDK and JDK 21.

```bash
scripts/android.sh build   # compile the cdylib and package the APK
scripts/android.sh run     # install and launch on a connected device
scripts/android.sh log     # filtered logcat
```

To create Linux and Android distribution artifacts together:

```bash
bash scripts/release.sh dist/geodesic-release
```

The release script uses `~/.android/geodesic-release.jks` by default. Set
`ANDROID_KEY_ALIAS`, `ANDROID_KEYSTORE_PASSWORD`, and `ANDROID_KEY_PASSWORD`
without putting them in the repository.

See `docs/agents/maintenance.md` for toolchain paths, environment variables
and the manual commands.

The embedded ETC archive is included as derived data, but its redistribution
rights are not yet confirmed. The release workflow must not be treated as
redistribution approval.

## Documentation

- `AGENTS.md` - entry point for contributors and agents
- `docs/agents/domain.md` - domain glossary
- `docs/agents/product.md` - product decisions and scope
- `docs/agents/architecture.md` - crate boundaries and implementation order
- `docs/agents/quality.md` - quality gates
- `docs/agents/maintenance.md` - build, test, Android and release workflows

## License and attribution

Geodesic is distributed for non-commercial use only.

It is not affiliated with or endorsed by GeoGebra. No GeoGebra UI assets are
bundled. GeoGebra source code is used as an implementation reference under the
EUPL 1.2; see `AGENTS.md` for the rules on copying code and attributing assets.
