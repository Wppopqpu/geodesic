# Canvas rendering

The canvas uses Lyon path tessellation and Bevy `Mesh2d` rasterization. Filled
markers and wide strokes are triangle meshes, not scanlines or repeated gizmos.
`path_renderer.rs` is an internal GUI boundary with separate path fill and stroke
operations; it accepts line segments and Bezier paths independently of the
geometric domain. Lyon is required because Bevy's primitive meshes do not supply
general path fill/stroke tessellation. It does not enter the core dependency tree.

## Coordinates and classification

- Core extraction removes complex homogeneous scale and phase before testing
  reality. Original complex coordinates remain unchanged. GUI picking and SVG
  use the same extraction as the canvas.
- A normalized imaginary residual at most `1e-8` is accepted as numeric noise;
  residuals between `1e-8` and `1e-5` are numerically uncertain; larger residuals
  are classified non-real. Ill-conditioned affine division is also uncertain.
  These are floating-point policies, not certified error estimates.
- Only renderable values enter paths. Non-real, infinite and uncertain objects
  remain in the algebra panel with a visibility explanation.
- Positions are transformed into viewport-local logical pixels using `f64`
  before conversion to mesh `f32`. Infinite lines are clipped to the viewport.
  Marker radii and stroke widths stay fixed in logical pixels across camera zoom.
- Lyon flattening tolerance is `0.1` physical pixel, adjusted for the window's
  scale factor. This controls path approximation, not upstream numeric error.

## Appearance and ordering

Each canvas pane uses a mesh asset containing painter-ordered triangles for the
visible geometry. Panes can share a mesh when their paint inputs match.
Selection and tool halos precede their object. Vertex colors retain alpha; the
material uses alpha blending and the canvas cameras use four-sample MSAA. There
is no overlap between repeated parallel strokes to darken a wide line.

Persisted point diameter and line width are measured in big points (`bp`) and
converted to logical pixels for the canvas. The style editor accepts point
diameters from 1.5 to 13.5 bp and line widths from 0.25 to 5 bp. Point radius
is clamped to 1–9 logical pixels. Opening the editor does not create a style
override.

Behavior references, independently reimplemented from local GeoGebra sources:

- `DrawPoint.java`, `Drawable.java::updateStrokes`, and
  `GeoElement.java::getSelColor`: point, stroke, and selection rendering.
- `DrawConic.java` and desktop/web `GGraphics2D` adapters: separate path fill and
  stroke operations, including Bezier curves and independent hyperbola branches.

Segments and vectors are clipped by the viewport raster boundary; rays
calculate their forward viewport endpoint, and vectors add a filled arrow head.
The toolbar uses typed input state and submits `GeoCommand` values; it does not
reproduce GeoGebra's integer mode system.

Circles, arcs, sectors, polygons, and renderable conics are also drawn on the
canvas. Conic rendering extracts a real locus: real coefficients alone do not
guarantee one. Labels preserve ASCII case and compare case-sensitively;
`.ggb` import keeps their original spelling.

## Verification

`cargo test --workspace` includes normalized projection cases and mesh-area tests
for filled disks, fractional-width strokes, alpha preservation and Bezier paths.
The opt-in GPU test checks actual pixels for fill, ordering, transparency, fixed
marker size and complex-object visibility, and writes a reviewable screenshot:

```sh
cargo test -p geodesic_gui capture_canvas_paths -- --ignored --nocapture
GEODESIC_TEST_DPI=2 GEODESIC_TEST_ZOOM=0.08 \
GEODESIC_TEST_SCREENSHOT=/tmp/opencode/geodesic-paths-hidpi.png \
cargo test -p geodesic_gui capture_canvas_paths -- --ignored --nocapture
```

A display and working GPU adapter are required. The default screenshot path is
`/tmp/opencode/geodesic-paths.png`; set `GEODESIC_TEST_SCREENSHOT` on other systems.
