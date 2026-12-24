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
- Autosave and the recovery prompt cover only the active document. Other dirty
  tabs stay intact in memory until the process exits, so a pause protects the
  active one and keeps the rest rather than dropping them.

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
- Intersection branch numbers are canonical indices into the ordered solution
  list: points contained in both loci come first and points outside a bounded
  locus come last. The numbering is part of the project format, so it may
  change between pre-release versions when the canonical order changes.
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

## Localization

- Use Fluent for future localization, chosen after comparing it with
  `rust-i18n`. This is a planned decision, not an existing integration.
- The Rust crates, language coverage, system locale handling, runtime switching,
  resource validation, and implementation milestones remain undecided.

## Touch layout

- Every interactive chrome control has at least a 36-point hit target on
  touch-first platforms. One egui style pass, gated by `UiPlatform::touch`,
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
