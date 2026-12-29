# Product decisions

Confirmed scope and design decisions. Change them only with an explicit
decision, and update this file when one changes.

## Scope and platforms

- Target GeoGebra Classic 6 as a long-term compatibility reference, not as an
  all-at-once first release.
- The first vertical slice is point-and-line projective geometry only.
- The first GUI target is native desktop: Linux, macOS, and Windows.
- Web/WASM is a later adapter; do not make first-release choices that require
  it, but keep the core platform-neutral.
- The project is one process with strict crate boundaries. It is not initially
  a local or remote geometry server.

## Documents and tabs

- The workspace holds several open documents, one per tab. Each document owns
  its project, Lisp draft, selection, tool input, and undo history; the tab
  strip shows every open document with its name and a dirty marker.
- New File adds a fresh untitled document. Open reuses a pristine untitled tab
  and otherwise adds a tab. Save All saves every dirty document in tab order.
- Tabs can be reordered by mouse drag, or by long press followed by drag on
  touch. A normal touch swipe scrolls the strip. Reordering preserves document
  identities and pane assignments.
- Closing a clean tab closes it immediately. Closing a dirty tab asks Save,
  Discard, or Cancel; Save closes it only after the write succeeds and the
  document has no newer edits.
- The canvas is a fixed left/right split of at most two panes. The right pane is
  hidden by default and toggled from the View menu; on touch its control is a
  36-point target. Tabs stay global: clicking a tab assigns that document to the
  active pane. Each pane keeps its own shown `DocumentId`, view (camera
  translation and scale), pointer state, and rectangle, so one document can be
  shown in both panes with independent views. Document state (project,
  selection, history, revisions) stays shared by `DocumentId`.
- The active pane drives the chrome: one toolbar, algebra panel, style panel,
  command bar, tool HUD, and dialog set operate on the active pane's document.
  Clicking a pane makes it active.
- On platforms with recovery storage, lifecycle protection snapshots only the documents that
  need recovery: those with unsaved project edits or a pending/invalid Lisp
  draft, together with their bound locations, pane assignments, and views.
  Clean documents are omitted; if a pane referred to an omitted document, it
  falls back to the first recovered document while keeping its view. Dirty
  work is also snapshotted periodically. It does not write the original
  documents. A recovery prompt offers the newest snapshot on the next start.
  Undo/redo history and transient pointer and tool interactions do not survive
  a restart; forced termination and power loss can still predate the last
  successful snapshot.
- Save writes directly to the location bound to that `DocumentId` when the
  document was opened or successfully saved, including a desktop path or
  Android URI retained in a recovery copy. Save As always asks for a new
  destination. A new document, or a recovered document whose recovery copy has
  no original location (including legacy copies), asks for a destination on
  ordinary Save; cancellation or failure never replaces the previous bound
  location.

## Initial geometric capability

The first deliverable includes:

- free and dependent points;
- real projective lines;
- incidence and line intersection;
- parallel and perpendicular constructions in the real affine chart;
- selection, dragging, pan, zoom, undo, and redo;
- point and line labels;
- direct styles and named style presets;
- the Lisp project format, command bar, SVG export, CLI JSON mode, and MCP
  adapter.

Circles, arcs, polygons, conics, functions, CAS, spreadsheets, 3D geometry,
and broad Classic 6 tool parity are explicitly later milestones.

## Numeric and projective model

- Follow GeoGebra's numeric-first approach: use `f64` for ordinary geometric
  evaluation, with configurable tolerances initially aligned to GeoGebra's
  `STANDARD_PRECISION = 1e-8` and `MIN_PRECISION = 1e-5`.
- Keep comparison and degeneracy policy centralized. Never scatter ad-hoc
  epsilon tests through algorithms or rendering code.
- Real-affine extraction must be invariant under nonzero complex homogeneous
  scaling. Normalize before testing reality; preserve the original complex data.
  `NumericallyUncertain` means the display classification is near a tolerance
  boundary or an ill-conditioned affine division, not a proof of non-reality.
  Keep such objects in the algebra surface and omit them from canvas paths.
- Represent 2D projective points with homogeneous complex coordinates and
  projective lines with homogeneous complex coefficients.
- Render only the real affine chart in the initial canvas. Do not claim that a
  2D canvas fully visualizes complex projective space or all of the real
  projective plane topology.
- CLI, MCP, Steel scripts, and the Ex command bar may create complex objects.
  They appear in the algebra/inspector surface but remain hidden from the
  canvas unless they evaluate to a renderable real affine object.

## Identity and naming

- A `Label` is the unique canonical identity of every public geometric object.
  Do not introduce public UUID references as an alternative identity system.
- Reject duplicate labels and invalid renames.
- Use Rust-like public naming everywhere:
  - types and enum variants: `PascalCase`;
  - functions, fields, commands, and Steel primitives: `snake_case`;
  - labels: `::`-separated ASCII identifier segments (letters, digits, underscores); preserve user-provided case;
  - CLI subcommands: `kebab-case`.
- Prefer explicit namespaces in Steel, for example
  `(geo::line_through point_a point_b)`.

## Project format and scripting

- The project format is a versioned S-expression document. Do not select or
  introduce a filename extension until it is explicitly decided.
- Initial intersection solutions are ordered as real finite, real infinite,
  non-real finite, and non-real infinite, with points on bounded loci before
  points on their supporting extensions. Ordinary intersection definitions
  retain numbered branch identities across sufficiently small, unambiguous
  edits. A tangent root occupies as many slots as its intersection multiplicity;
  coincident branches can therefore denote the same point.
- A remaining intersection re-evaluates its explicit exclusions and selects
  from the shared pair's stable slot ordering. Each excluded label consumes one
  occurrence; it must evaluate to an actual intersection of both loci or the
  result is undefined. Remaining intersections with a segment or ray may
  return an intersection on its supporting line outside the bounded locus;
  ordinary intersections outside a bounded locus are undefined.
- The GUI treats a point as already marked for a pair only when the same label
  has an automatic or explicit mark on both tracks and is currently incident
  with both. Explicit ignored marks count here, even though they do not
  participate in visible extent or audits. The two marks for one label consume
  only one occurrence. An undefined or nonincident mark is not selected as an
  exclusion for a newly created intersection; an existing remaining
  intersection that explicitly excludes that point remains undefined.
 - Version 16 persists canonical tangent definitions as stateless 1-based
   candidate slots; tangent slots expand multiplicity and do not introduce a
   separate branch-state system. Common-tangent files persist only the
   canonical object labels and four shared dual-line anchors. Schema 17
   renderability and outer/inner metadata remain readable for compatibility but
   are discarded and recomputed at runtime. Version 19 persists shared
   intersection branch anchors only; ordinary and remaining view permutations
   are runtime state and are never written. Versions 15--18 read legacy
   `intersection_views`, migrate their numbered definitions to stable anchor
   slots, and do not write the views again. Version 14 ordinary anchors are
   migrated while preserving their numbered branch mapping. Versions 1--13
   initialize ordinary branch identities using the former order, except that
   repeated roots now occupy multiple slots immediately. Remaining intersections
   use the new initial ordering, validity, and multiplicity rules immediately,
   so an old document can display a different result on load. Subsequent edits
   follow the shared slot identities instead of sorting them again. Loading
   alone does not write a file or mark it dirty.
- Version 16 also accepts `(mark_tangency tangent conic [trivial|ignored])`
  alongside the existing `(mark track point [trivial|ignored])` form. Tangency
  marks use the same mark map, are keyed by the tangent line and conic, and
  derive their contact through the conic pole. Automatic tangency relations are
  regenerated only for a verified real, determinate tangent and are never
  treated as ordinary two-track intersection exclusions. Versions 1--15 reject
  the tangency form while continuing to load ordinary incidence marks.
 - Version 15 legacy files may contain `(intersection_views ...)`; these forms
   are validated and migrated on load, but current files write only
   `(intersection_state first second slot ...)`. A slot is `none` or
   `(point x_re x_im y_re y_im z_re z_im)` in homogeneous coordinates. Slot
   counts must match the pair's geometric maximum, coordinates must be finite
   and nonzero, and duplicate, malformed, or unreferenced states are rejected.
  Version 14 ordered state records remain readable; if both input orders have
  saved anchors, current distinct roots are used to match them into one pool
  and keep their ordinary views. If current roots are unavailable or repeated,
  equivalent historical anchors are merged and distinct historical anchors can
  occupy unbound slots; ambiguous histories cannot be uniquely reconstructed.
- Branch matching is deterministic for a given construction state but is not a
  proof of continuity at multiple roots, coincident loci, numerical tolerance
  boundaries, large input jumps, or loops around complex branch points.
- Constructed circles retain local center and radius data, so line-circle and
  circle-circle intersections do not depend on recovering a small radius from
  large expanded coefficients. General conics and circle-general-conic pairs
  remain subject to coefficient conditioning. For a circle paired with a
  general conic, the solver estimates rounding in the conic terms translated
  to the circle center against the local quadratic and linear scales. If the
  estimate exceeds the intersection tolerance, or a computed root fails
  incidence, the pair returns `UnreliableConicIntersection` rather than using
  that result. This conservative check can reject valid pairs and is not a
  proof of accuracy or completeness; expanded coefficients already lost
  during construction or transformation cannot be recovered. Very distant
  finite points can still be classified as numerically uncertain for rendering,
  and no global continuity or accuracy guarantee is implied.
- Projective point equivalence checks whether the original homogeneous `z` is
  zero before normalization. When affine division overflows or normalization
  underflows `z`, a bounded homogeneous comparison uses a capped relative
  rounding allowance. Subnormal rounding can make a scaled representation
  impossible to distinguish reliably; such cases may conservatively compare
  unequal, and exact equivalence at every floating-point scale is not promised.
- Data sections are parsed and schema-validated before evaluation. Project
  loading must not accidentally execute arbitrary data forms.
- Use Steel as the embedded Scheme runtime. Pin a compatible `0.8.x` release
  behind a local adapter crate so pre-1.0 Steel API changes do not leak into
  the rest of the workspace.
- Use a data parser/serializer such as `lexpr` for project data and Steel only
  for explicit script sections. Keep persistence independent from the VM.
- Scripts execute only inside the application and receive only registered
  geometry/UI primitives. Do not expose file, network, process, FFI, or dynamic
  module-loading capabilities.
- Scripts run with GeoGebra-like incremental semantics: each valid command
  commits immediately; a later failure stops that script and does not roll back
  earlier committed commands.
- Bound execution with instruction/step, recursion, allocation, and event-loop
  recursion limits. Always report script source locations and the command that
  failed.

## Compatibility

- `.ggb` support is read-only in the first release.
- Convert supported point-and-line objects into native objects.
- Represent unsupported objects as `CompatibilityPlaceholder` values with their
  label, source type, definition summary, and known dependencies.
- Emit a structured compatibility report in the GUI, CLI JSON output, and MCP.
  Never silently discard unsupported content.
- Ignore imported GGBScript entirely in the first release. Do not execute,
  preserve, or attempt best-effort translation of it.
- `.ggb` export is a later milestone.

## Visual design and themes

- Use Bevy for the geometry canvas and `bevy_egui` for application UI.
- UI themes are user preferences. Provide system, light, and dark themes first.
- Canvas settings are project data: background, grid, axes, and object styles.
  Opening a project must not override the user's toolbar and panel theme.
  New projects start with the grid and axes hidden; a project's saved settings
  decide what is drawn.
- Points support shape, size, fill, stroke, stroke width, opacity, and label.
- Lines support color, width, solid/dashed/dotted patterns, opacity, endpoint
  or arrow options, and label.
- A `StylePreset` may be referenced and locally overridden by an object.
- SVG output must preserve supported point and line style semantics.
- The GUI exports SVG and PNG through the same content-framed export view. PNG
  uses the CLI's default 2x rasterization scale. The File menu chooses a new
  destination; `:export svg` and `:export png` reuse their respective last
  destinations, while `:export svg as` and `:export png as` choose a new one.

## Localization

- The GUI loads external Fluent resources from `assets/locales` through
  `fluent-bundle`; language text is not compiled into the application binary.
- English (`en-US`) and Simplified Chinese (`zh-CN`) are supported. The active
  system locale is selected at startup; `GEODESIC_LOCALE` provides a deterministic
  override for development and tests. Unsupported locales fall back to English.
- GUI chrome, tool names and documentation, dialogs, and transient status
  messages are localized. Command keywords, geometric labels, LaTeX, project
  contents, and CLI/MCP output remain language-neutral.
- Message severity is explicit in `GuiState::MessageType`; the UI never infers
  error styling from a translated string prefix.
- Locale switching at runtime and a language preference control are not part of
  this milestone.

## Touch layout

- Every interactive chrome control has at least a 36-point hit target in the
  `mobile` build. One egui style pass, gated by `UiPlatform::touch`,
  sets the target size, padding, spacing, menu margins, scroll-bar width, and
  text sizes; desktop keeps egui's defaults exactly.
- Hand-painted controls (toolbar icons, stack entries, view buttons, algebra
  rows, palette swatches, text fields) size themselves from the same gated
  value because they ignore the shared style.
- The touch toolbar uses two 36-point rows, side panels default wider, and
  floating windows, menus, and prompts constrain themselves to the viewport
  above the IME inset and scroll when taller than it.
- The point-tool group includes the perpendicular foot and ETC center tools.
  ETC center takes three ordered real finite points A, B, C, then opens a
  searchable center browser with ordinary and A/B/C extraversion selection.
  The resulting point receives an automatic unique label and preserves its ETC
  ID, selected mode, and ordered dependencies. Switching documents
  closes the browser without transferring pending input to another document.

## Vim-style command bar

- Implement an Ex-style command bar, not full Vim modal editing.
- `:` focuses the command bar when no text editor owns keyboard focus.
- The command bar supports history, completion, source-aware errors, and
  commands such as `:save`, `:export svg`, `:theme dark`, `:select point_a`,
  and `:line point_a point_b`.
- On touch platforms, the bottom command strip is always present: tapping it
  enters command mode and shows the soft keyboard. Completion is driven by
  tapping rows and swiping the list, with large on-screen previous, next,
  accept, and close controls; no Enter, Tab, or Ctrl+J/K is required.
- Text inputs and script editors retain conventional non-modal editing behavior.

## Automation and headless use

- The CLI is the canonical automation protocol. Human scripts, CI, and AI use
  the same deterministic operations.
- Support both human-readable output and line-delimited or request/response JSON
  output. Emit data to stdout and diagnostics to stderr.
- Implement MCP/JSON-RPC as an adapter over the CLI/core command surface, not
  as an independent geometry implementation.
- Initial headless rendering guarantees SVG only. It must operate from a core
  `GeometrySnapshot` and never launch Bevy.
- Expected first commands include `validate`, `import`, `render-svg`, and a
  structured `eval`/command endpoint. Define exact flags and JSON schemas before
  making them public.
