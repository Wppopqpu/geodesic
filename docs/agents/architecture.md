# Architecture

## Intended workspace boundaries

Keep workspace crates dependency-directional. The following names describe the
intended responsibilities; adjust only with a documented reason.

```text
geodesic_core         <- domain model, construction graph, evaluation, tolerances
geodesic_desktop_shared <- desktop-only Rust library for shared application crates
geodesic_document     <- project document model, styles, presets, captions, visual constants
geodesic_etc          <- external ETC triangle-center data and expression evaluation
geodesic_presentation <- view geometry, axis labels, embedded math font shared by renderers
geodesic_io           <- S-expression persistence and read-only .ggb import/reporting
geodesic_lisp         <- Steel adapter and registered geometry primitives
geodesic_svg          <- deterministic SVG rendering from GeometrySnapshot
geodesic_cli          <- clap commands and JSON automation protocol
geodesic_mcp          <- MCP/JSON-RPC adapter over core/CLI command semantics
geodesic_gui          <- Bevy canvas and bevy_egui application
geodesic_android      <- Android cdylib entry, JNI bridge and platform services
```

Rules:

- `geodesic_core` must not depend on Bevy, egui, Steel, clap, MCP, filesystem
  UI state, or platform APIs.
- Rendering consumes immutable snapshots; it does not mutate constructions.
- Intersection root slots and their ordinary/remaining order mappings are shared
  by both input orders of each locus pair. Explicit exclusions consume matching
  occurrences from this shared pool rather than tracking a second point set.
  Intersection branch anchors are core construction state, captured in undo
  units and persisted by the document adapter. Evaluation uses a private copy;
  drag previews carry their own successive branch state and commit it together
  with the final edit. Successive previews and the commit must target the same
  edit, but the release position can differ from the last preview position.
- Constructed circles retain complex affine center and squared radius alongside
  their expanded projective coefficients. Circle incidence, parameterization,
  similarity transforms, and line-circle or circle-circle intersections use
  that local data; expanded coefficients alone can lose small-radius detail
  after large translations. General conics retain the coefficient-only path.
  Mixed circle/general-conic intersection checks the rounding budget of the
  translated conic coefficients and validates returned roots; a failed check
  produces `UnreliableConicIntersection`, not a candidate point.
- UI input, CLI requests, MCP requests, and scripts produce validated
  `GeoCommand` values and use one application service to apply them.
- Do not expose `Arc<Mutex<_>>`, Bevy `Entity`, Steel value types, or renderer
  types from the core public API.
- Keep public APIs deliberate and re-exported through crate roots. A public item
  is a compatibility promise.
- Core conic duality uses the coefficient order
  `[a,b,c,d,e,f]` for `a*x^2 + b*x*y + c*y^2 + d*x*z + e*y*z + f*z^2`.
  Its symmetric matrix has off-diagonal entries `b/2`, `d/2`, and `e/2`.
  For a non-degenerate primal matrix `Q`, the dual matrix is projectively
  `adj(Q)` and its coefficient cross terms are twice the dual off-diagonal
  entries. Polar lines are `Q*p`, poles are `adj(Q)*l`, and tangent
  candidates come from intersecting the dual conic with the dual line of a
  point. Singular conics return `ProjectiveError::DegenerateConic`; candidate
  ordering is not part of the dual API contract. The explicit
  `canonical_tangent_lines_from_point` and `canonical_common_tangent_lines`
  APIs add stateless product ordering on top: real lines first, same-side
  common tangents before opposite-side tangents when both primal centers are
  finite and real, then contact-angle order with normalized dual-point order as
  a tie-breaker. A missing or infinite center uses dual-point order directly;
  persistent branch identity remains a construction-state concern.
  Construction evaluation orients real tangent candidates with finite real
  contacts using the polar of the contact on the associated conic. Common
  tangents use the lexicographically first input label so exchanging inputs
  does not change the direction. Candidates without a usable finite real
  contact retain their solver representative. This changes the meaning of
  existing point-on-tangent parameters and can move such points in older files.
- Keep platform-specific code at adapter edges. `geodesic_gui` keeps
  `#![forbid(unsafe_code)]`; Android entry points, JNI and other unsafe
  integration belong in `geodesic_android`.
- The GUI `mobile` Cargo feature selects touch-first interaction and layout,
  including canvas gestures and hit tolerances. Android enables it through
  its target-specific GUI dependency; desktop can select it independently.
  File backends, platform lifecycle requests and Android's IME bridge remain
  platform capabilities rather than consequences of that UI mode. Periodic
  recovery requires a backend that explicitly supports recovery storage.
- Desktop GUI and CLI resolve their common domain, document, IO, presentation,
  ETC, and SVG implementations through `geodesic_desktop_shared`, a Rust
  library that re-exports those unchanged APIs. Workspace tests may link its
  `rlib`; Linux desktop packaging explicitly links its `dylib`. Android keeps direct
  dependencies on the original crates, so its entry remains one `cdylib` and
  does not require the desktop Rust dylib.
- `geodesic_core` depends on the platform-neutral `geodesic_etc` evaluator for
  ETC definitions. A shared catalog lazily reads the external index and caches
  a bounded number of shards; projects persist IDs, ordered vertices, and
  extraversion modes, not
  evaluated weights. Formula syntax is validated on insertion, while geometric
  degeneracy and numeric singularities remain recoverable during evaluation.
  ETC's explicit `x : :` shorthand evaluates `x` over cyclically permuted
  formula contexts; incomplete partial triples and bare single expressions are rejected.
  `ReferenceTriangle` remains a positive Euclidean triangle; signed formula
  scalars and angles live in a separate algebraic context. The archive stores
  one selected formula per center: transformed results are not guaranteed to
  agree with extraversions of algebraically equivalent alternative formulas,
  especially across radicals and singularities.
  The redistribution rights of the existing archive remain unverified.
- The command bar accepts `:etc_center label id A B C`; its project form is
  `(etc_center label id A B C)`. Steel uses `(geo::etc_center label id A B C)`
  and JSON adapters use `add_etc_center` with `label`, `id`, `first`, `second`,
  and `third`. All default to central. The command bar accepts an optional
  final `central|a|b|c`; CLI uses `--extraversion`, JSON uses `extraversion`,
  and Steel uses `(geo::etc_center_extraversion label id A B C mode)`.
  Schema 13 stores noncentral modes as
  `(etc_center_extraversion label id A B C mode)`, so old readers reject the
  version or unknown form rather than silently interpreting it as central.

## File access

The GUI requests file interactions through the `FileBackend` boundary in
`geodesic_gui`; outcomes carry document bytes, a display name, and an opaque
`FileLocation` (a desktop `PathBuf` or Android SAF URI). Each `Document` owns
its bound location by `DocumentId`, so ordinary Save writes that exact
location; Save As and location-less documents use a picker. A failed or
cancelled operation never replaces the bound location. Export rendering
happens on the GUI thread before the file request starts. Desktop's
synchronous `rfd` picker blocks that thread until it returns; Android launches
SAF on the Java main thread and writes on its file worker, with the result
applied on a later GUI frame.

- Desktop implements the backend with `rfd`. The last SVG and PNG paths are
  tracked independently; a failed write does not replace the remembered path.
- Android implements it in `geodesic_android` with the Storage Access Framework.
  Java owns content URIs, and only operation codes, display names, opaque
  location strings, and cache paths cross the JNI bridge. Ordinary project
  Save receives the URI from its `Document` and calls `openOutputStream` on
  that URI; it never creates a same-named replacement. SVG and PNG retain
  separate last URIs.
- Each Android file request carries a process-unique request ID through Java
  callbacks. The Rust backend accepts only the currently expected ID; duplicate
  or late callbacks are discarded and any staged cache file they carry is
  removed. Activity recreation saves and restores the pending request identity,
  while file-worker rejection reports a failed operation instead of panicking.
- Native project creation requests `application/octet-stream` with the exact
  `.geodesic.lisp` title so providers do not infer `.txt`. If a provider still
  returns exactly `requestedName + ".txt"`, Java attempts `renameDocument`,
  reapplies the URI grant to the returned URI, and verifies its display name
  before writing. User-edited names that differ from that exact string are
  preserved. SAF does not expose whether a user intentionally entered the exact
  `requestedName + ".txt"` string, so that ambiguous case uses the same
  verifiable repair path and fails explicitly when rename, collision handling,
  URI permission, or writing cannot be confirmed; it is never reported as a
  correctly named save.
- `geodesic_android` owns recovery files in an application-private persistent
  directory. Each process reserves a separate numbered workspace snapshot, so a
  damaged or dismissed copy is never overwritten and legacy cache files remain
  available for migration. Writes use a synced temporary file and atomic rename.
  Recovery reads reject copies over 64 MiB before allocating their contents and
  retain the rejected state for explicit user recovery handling.
  Touch platforms take periodic snapshots while the workspace is dirty and make
  a bounded final lifecycle attempt; process death before that attempt, forced
  termination, and power loss remain outside the guarantee.

## Text and fonts

- The egui adapter puts the platform's proportional and monospace faces before
  egui's bundled faces and appends discovered script fallbacks after them. Linux
  uses fontconfig matches; other platforms use fontique's system database.
  Candidates are validated with egui's font parser, including collection face
  indices, and unavailable or invalid files are skipped. Android additionally
  queries common CJK family names and selected system/product font paths because
  its fontique backend cannot resolve every `fonts.xml` fallback entry or scan
  every device font directory. Discovery uses representative characters,
  not exhaustive Unicode coverage, and depends on fonts installed on the device.
- Algebra and canvas captions first use `latex-rust` with the embedded math
  face; on layout failure the GUI displays the raw source through egui (if
  the math face itself cannot load, canvas captions are omitted). The
  math engine itself does not use egui's font chain, so mixed CJK/math
  typesetting is not fixed by the UI fallback. SVG export independently creates
  deterministic paths using the embedded math face; it does not use system
  fonts and cannot export missing glyphs in that face. Optional PNG rendering
  resolves external SVG text only against explicitly supplied font bytes.
  PNG rasterization rejects images above 67,108,864 pixels before allocating
  the RGBA buffer (256 MiB at the limit); it does not reduce export scale or
  alter the SVG. This is not a peak-memory guarantee: encoding, SVG parsing,
  project data, and other allocations require additional memory, and allocation
  can fail even at or below the limit.
  The new public `PngError::PixelLimit { width, height }` variant is a
  source-incompatible change for downstream exhaustive matches on `PngError`;
  callers must handle this variant or add a fallback arm. The error reports the
  requested raster dimensions so callers can explicitly choose a smaller scale.

## Implementation order

1. Create the workspace and domain-only `geodesic_core`; define the glossary as
   Rust types, label validation, error taxonomy, projective coordinate types,
   construction graph, and command application boundary.
2. Add evaluation, tolerance policy, dependency invalidation, transactions/undo
   units, and unit/property tests for point-line incidence and degeneracy.
3. Define the versioned S-expression schema and implement validated load/save in
   `geodesic_io`; add fixtures and round-trip tests before GUI work.
4. Add the Steel adapter with only registered application primitives, resource
   limits, event dispatch, incremental command semantics, and script tests.
5. Implement deterministic `geodesic_svg` and the CLI. Prove headless SVG output
   with golden tests.
6. Implement point-line `.ggb` import plus structured compatibility placeholders
   and reports.
7. Implement the Bevy/egui desktop adapter: canvas, interaction, style editing,
   algebra/inspector handling for complex objects, themes, and Ex command bar.
8. Add MCP/JSON-RPC over the already-tested command API.
9. Add later geometry families only after their domain model, file-schema impact,
   import behavior, rendering behavior, CLI behavior, and tests are specified.

## Frosted chrome

The canvas renders under the whole chrome, and every chrome surface is
frosted glass over it:

- The two canvas pane cameras render into an offscreen window-sized `Image`
  instead of the window. Each pane's camera viewport covers its half of the
  whole window, while its origin is compensated so the visible pane rectangle
  keeps exactly the same world-to-screen mapping as before. Interaction,
  captions, axis labels, and picking keep using the visible pane rectangles.
- Each pane keeps its own mesh entity, transform, visibility, and render layer.
  The Bevy mesh asset may be shared only when the panes' complete `PaintInputs`
  match, including origin, render size, view scale, pixel scale, palette, and
  transient pointer/tool state. A pane that changes inputs detaches before
  rebuilding so it cannot mutate an asset still used by the other pane.
- The egui camera owns the window clear and draws the sharp canvas image as
  the bottom egui layer. Glass surfaces sample a quarter-resolution blurred
  copy of the same image, produced by a box downsample followed by two
  separable Gaussian passes (`GlassBlurMaterial` on full-window quads). The box
  step averages the exact 4x4 source footprint of every reduced texel, so thin
  canvas lines stay continuous instead of falling between Gaussian taps.
- The blur pass is gated by a dirty stamp over pane views, document and
  preview revisions, window size, palette, and transient canvas state, so an
  idle scene never re-blurs. A short warm-up keeps the pass enabled until a
  late-compiled pipeline has drawn at least once.
- Every surface paints the blurred backdrop opaquely and its tint over it;
  a merely translucent tint would let the sharp canvas show through and read
  as transparency instead of frost. Floating windows are the clearest,
  text-heavy sidebars and the toolbar the most opaque.
- Panels are borderless, transparent containers. Each chrome card owns its
  rounded border and glass, and the gaps between cards show the canvas.
  The modal backdrop keeps the interface visible under a translucent veil.
- GUI SVG and PNG exports use the active pane's `ViewSpec` as the base for
  `render_project_for_export`. This is not a viewport crop: the shared export
  view frames visible project content at the fixed normal scale with a margin.
  With no content it uses the default span and the base center. The base also
  supplies the canvas chrome; caption placement and unbounded geometry can
  depend on the derived export view. PNG rasterizes the same SVG at 2x, without
  lowering the scale when the raster exceeds its pixel limit.
