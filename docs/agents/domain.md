# Domain glossary

Use these terms consistently in code, docs, CLI output, and user-visible
errors.

| Term | Meaning |
| --- | --- |
| `Project` | The complete persisted geometric document: construction, document settings, canvas settings, style presets, and scripts. |
| `Document` | One open project plus the editing state that belongs to it: Lisp draft, selection, tool input, and undo history. |
| `DocumentId` | Stable identity of one `Document` in a `Workspace`; file requests and outcomes route by it. |
| `Workspace` | The open documents in tab order and the panes showing them. The active document is the one in the active pane. |
| `Pane` | One side of the fixed two-pane canvas split: the `DocumentId` it shows, its own view, pointer state, and rectangle. At most two panes exist, left and right. |
| `GeometricObject` | A named object in a `Project`, such as a point or a line. |
| `Label` | The unique, user-visible ASCII identifier of a `GeometricObject`. A label preserves case and is its canonical public identity. |
| `Construction` | The ordered dependency graph and command history which derive dependent objects from inputs. |
| `FreeObject` | A geometric object created from literal input and independently movable when its domain permits it. |
| `DependentObject` | A geometric object derived from other objects or expressions. |
| `ProjectivePoint` | A point represented internally by homogeneous coordinates. |
| `ProjectiveLine` | A line represented by homogeneous coefficients and evaluated through projective incidence. |
| `DualConic` | The projective conic in line coordinates defined by the adjugate of a non-degenerate primal conic matrix. |
| `PolarLine` | The line `Qp` associated with a point `p` under a non-degenerate conic `Q`; on the conic it is the tangent. |
| `PolePoint` | The point `adj(Q)l` associated with a line `l`; for a dual-conic line it is the tangent contact point. |
| `PolarConic` | A normal `Conic` derived from a non-degenerate reference conic `R` and target conic `T`. `PolarLines` uses `R^-1 T R^-1` and is the locus of polars of points on `T`; `PoleLocus` uses `R T^-1 R` and is the locus of poles of tangents to `T`. Both formulas are evaluated projectively with adjugates, and the reference is always the first selected conic. |
| `AffineSegment` | A closed bounded straight locus between two distinct real finite `ProjectivePoint` values. |
| `AffineRay` | A one-sided straight locus starting at one real finite `ProjectivePoint` and passing through another. |
| `AffineVector` | A directed real-affine displacement represented by distinct start and end points. |
| `FilledPolygon` | A real-affine filled region described by an ordered vertex sequence; its boundary does not create separate geometric objects. |
| `RealAffineChart` | The initial renderable chart of the real locus, displayed as ordinary 2D Euclidean coordinates. |
| `ComplexObject` | A valid object over complex coordinates which is not renderable in the real affine chart. |
| `LocusParameter` | A parameter along a supporting locus: real for ordinary affine motion; complex on an unbounded straight locus (the projective line apart from its point at infinity) or on a circle (a complex polar angle), but never on a bounded or directional locus. On a line it is measured against the stored homogeneous orientation, so the evaluated point stays continuous while the locus moves. |
| `StylePreset` | A named reusable set of point or line visual properties stored in the project. |
| `CompatibilityPlaceholder` | A read-only representation of a `.ggb` object unsupported by the current native model. |
| `Caption` | A display-only LaTeX string attached to a `Label`. It never changes object identity and is rendered by the algebra panel, the canvas, and SVG export. |
| `Script` | A Steel/Scheme program attached to a project event and restricted to registered application primitives. |
| `GeoCommand` | A validated command that changes a `Construction` or a project-level setting. |
| `GeometrySnapshot` | An immutable evaluated view of a project used by renderers and adapters. |
| `BuiltinObject` | An immutable projective object supplied by every `Construction`: the circular points `builtin::I = (1 : i : 0)` and `builtin::J = (1 : -i : 0)` and the line at infinity `builtin::infinity_line`. Built-ins are never persisted or undone. |
| `PointValue` | The projective point an object denotes in a point position: a point itself, or the point at infinity of a directed straight object (line, segment, ray, or vector). This is a notation-level coercion; the object keeps its own kind. |
| `IntersectionBranch` | An identity slot in the shared solutions of an unordered pair of loci. Its remembered projective position follows the slot through sufficiently small, unambiguous edits; coincident roots retain their multiplicity. |
| `RemainingIntersection` | A dependent point defined as the n-th surviving slot in a stable pair ordering after each explicitly listed point consumes the nearest unconsumed occurrence. Finite real exclusions use Euclidean distance; other projective exclusions use phase-invariant homogeneous distance. An undefined exclusion or an exhausted candidate pool makes the result undefined. A changed exclusion is re-matched against the shared slots. |
| `CircleDiameter` | A circle defined by two diameter ends: its center is their midpoint and its radius is half their distance, kept exact in complex affine coordinates. |
| `TriangleCenter` | A dependent point defined by three reference points and homogeneous barycentric weights `u:v:w` as `u*A + v*B + w*C`. The weights need not sum to one: a zero sum is a point at infinity and is never divided. Every reference point must be a real finite point; a vertex at infinity has no barycentric representative. |
| `ETCCenter` | A dependent point defined by an ETC ID, ordered vertices A, B, C, and a central or A/B/C extraversion mode. Its barycentric weights are re-evaluated from the current real finite nondegenerate triangle; invalid geometry, an angle at A whose sine is at most `STANDARD_PRECISION`, or a formula singularity makes the point temporarily undefined. |
| `ETCExtraversion` | An algebraic formula context relative to the original ordered vertices, not a new Euclidean triangle. In the A/B/C mode the corresponding side and angle are negated, the other angles become their supplements, and area is negated; semiperimeter and inradius use the signed values, while circumradius is unchanged. Trilinears convert using the signed sides. |
| `MarkRelation` | One persisted mark relation: historical `Incidence` records a point on a trajectory, while `Tangency` records a tangent line and conic; the tangency contact is derived from the conic pole and is not a second mark store. |
| `TangentFromPoint` | A dependent line selected by a 1-based canonical tangent candidate slot from a point to a non-degenerate conic. Candidate slots expand algebraic multiplicity; ordering is stateless and does not preserve branch identity. |
| `RemainingTangentFromPoint` | A dependent line selected by a 1-based position after each excluded supporting line consumes the nearest unconsumed stable tangent occurrence from a point to a non-degenerate conic. |
| `TangentAtPoint` | A dependent line tangent to a non-degenerate conic at a point verified incident with that conic; it is evaluated as the point's polar line and has no candidate-slot index. |
| `CommonTangent` | A dependent line selected by a 1-based common-tangent candidate slot of two non-degenerate conics. Candidate slots expand algebraic multiplicity; the construction stores four shared unordered-pair dual-line anchors so identities continue through sufficiently small edits and persisted project reloads. Renderability and outer/inner classification are recomputed at runtime and are not persisted. |
| `RemainingCommonTangent` | A dependent line selected by a 1-based position after each excluded supporting line consumes the nearest unconsumed stable common-tangent occurrence of two non-degenerate conics. |
| Tangent orientation | For a real tangent with a finite real contact, its stored representative is the polar of the finite contact on the point-tangent conic, or on the lexicographically first conic for a common tangent. This gives attached `PointOnLocus` objects a continuous direction under ordinary motion. Tangents without a usable finite real contact retain the solver's representative. Existing documents may place points attached to tangents on the opposite side compared with earlier versions. |
| `PerpendicularFoot` | The orthogonal projection of a point onto the supporting line of a line, segment, or ray; on a bounded track the foot may lie outside it. |
| `AffineConic` | The supported real affine locus of a projective conic: a circle, ellipse, hyperbola, or parabola, with parametric sampling used by renderers. |
| `RecoveryCopy` | A versioned workspace snapshot written to an application-private persistent session file; it contains only documents with unsaved project edits or a pending/invalid `LispDraft`, their bound desktop paths or Android URIs, and the pane assignments and views. A pane referencing an omitted clean document falls back to the first recovered document. Legacy copies contain one project without bound locations, and undo/redo history is not part of a copy. |

Avoid overloaded terms such as "entity", "node", or "element" when one of
the domain terms above is more precise.
