# ETC Data Quality and Rights Audit

Audit date: 2026-12-25

This is a quality audit of the ETC data already embedded in Geodesic. It does
not add, download, replace, or redistribute third-party ETC data. It also does
not establish a licence or permission to redistribute the existing archive.

## Rights Status

The archive is attributed to Clark Kimberling's *Encyclopedia of Triangle
Centers* (ETC), with the source URL recorded in
[`assets/ASSET_MANIFEST.md`](../../assets/ASSET_MANIFEST.md). The manifest
describes the ZIP as derived data rather than a verbatim ETC asset and records
non-commercial use as the current project-use note.

The third-party archive's redistribution rights remain unverified. Attribution
and non-commercial intent are not, by themselves, a redistribution licence.
This audit therefore leaves the rights item blocked; it is not a distribution
approval and makes no claim that the archive may be republished.

## Artifact Identity

The audited artifact is
`crates/geodesic_etc/assets/etc_centers.zip`.

| Fact | Value |
| --- | --- |
| SHA-256 | `35704b36b30fd33851e8682c0b9d16eb438d0f8a01a7065bc9818cb9404151f2` |
| Archive schema | `1` |
| Index center count | `67,109` |
| ID range present | `X(1)` through `X(73,268)` |
| Numeric IDs absent inside that range | `6,159` |
| Shard size | `512` IDs |
| Shards present | `144` |
| Recorded source | Clark Kimberling, *Encyclopedia of Triangle Centers*, <https://faculty.evansville.edu/ck6/encyclopedia/etc.html> |
| Archive provenance | Generated derived archive; not a verbatim source asset |
| Provenance commit | `bd375b9d420da93ac081476a82c58434d63f7b6d` (`feat(etc): embed the ETC center catalogue as a sharded archive`) |

The absent-ID count is an archive-range observation, not a claim that those
numbers are absent from every ETC release. The audit successfully loaded the
detail record for every indexed ID: no indexed record referenced a missing
shard, and no loaded shard omitted its indexed center.

## Audit Method

The audit used the public `geodesic_etc` API over the embedded ZIP:

1. Read the index through `CenterCatalog::centers()`.
2. Read every indexed detail through `CenterCatalog::detail(id)`.
3. Validate every coordinate string with `CenterDetail::validate()`.
4. Evaluate every syntactically valid detail in the central mode on the
   representative `ReferenceTriangle::new(4.0, 5.0, 6.0)`.
5. As a supplementary mode check, evaluate those same syntactically valid
   records in A-, B-, and C-extraversion.

The central and extraversion numbers below are probe results for that fixed
triangle. They identify current parser and evaluator behavior; they are not a
proof that a formula is nonsingular for every valid triangle.

## Data Quality Results

| Classification | Count | Meaning |
| --- | ---: | --- |
| Indexed records | 67,109 | Records advertised by `index.json` |
| Syntactically valid | 66,598 | Three explicit components or accepted `x : :` shorthand, with supported expression syntax |
| Central evaluation succeeds on 4:5:6 | 66,502 | Finite, non-zero homogeneous weights for the probe triangle |
| Central evaluation fails on 4:5:6 | 96 | 71 non-finite results and 25 division-by-zero results |
| Missing description | 87 | `description` field absent |
| Empty description | 0 | No empty or whitespace-only description observed |
| Empty coordinate string | 0 | No blank coordinate field observed |
| Barycentric records | 64,183 | Archive `kind` |
| Trilinear records | 2,926 | Archive `kind`; converted using signed side lengths |

The 511 records that did not pass syntax validation were classified as follows:

| Syntax classification | Count |
| --- | ---: |
| Malformed component count | 92 |
| Malformed partial components | 10 |
| Other malformed parser input | 246 |
| Unsupported characters | 149 |
| Unsupported symbols | 14 |
| **Total not syntactically supported** | **511** |

The unsupported-symbol group includes symbols such as `Tan`, the Greek
sigma/tau glyphs, and the Greek omega glyph `ω` that are not accepted in those
archive records. This is a data/parser compatibility finding, not a claim that
the corresponding mathematical definitions are invalid.

For the 66,598 syntactically valid records, the supplementary extraversion
probe produced:

| Mode | Success | Runtime failure |
| --- | ---: | ---: |
| Central | 66,502 | 96 |
| A | 66,254 | 344 |
| B | 66,264 | 334 |
| C | 66,265 | 333 |

Unknown IDs are a request-time category rather than an archive-record
category. `CenterCatalog::center()` and `CenterCatalog::detail()` return
`EtcError::UnknownCenter` without loading a shard for an ID absent from the
index. Existing tests cover `X(0)` and `X(u32::MAX)` through the core command
boundary.

## Formula and Geometry Scope

The evaluator supports the documented ETC vocabulary of side lengths
`a`, `b`, `c`; angles `A`, `B`, `C`; `s`, `R`, `r`, `S`, `SA`, `SB`, `SC`,
`SW`, `omega`, and `pi`; functions `sin`, `cos`, `tan`, `cot`, `sec`, `csc`,
and `sqrt`; arithmetic, powers, unary signs, parentheses, square brackets, and
implicit multiplication.

An explicit cyclic formula is accepted only in the exact three-component shape
`x : :`. The evaluator evaluates the same component over cyclic permutations
of the ordered formula context. Three non-empty components are evaluated
explicitly. Bare one-component expressions and incomplete or ambiguous partial
triples are rejected.

The `geodesic_core` adapter constructs a positive Euclidean
`ReferenceTriangle` from the current ordered real-affine vertices on every
evaluation. Coincident, non-finite, or near-collinear vertices produce an
undefined ETC point rather than a panic. Formula division by zero and
non-finite results are recoverable evaluation failures. Extraversion changes
the signed formula scalars relative to the original ordered vertices; it does
not create a second Euclidean reference triangle.

## Existing Behavioral Evidence

The following tests were present before this audit and were reviewed as
evidence for the ETC contract:

- `crates/geodesic_etc/tests/centers.rs`: representative centers, trilinear
  conversion, cyclic `x : :`, and unknown-center errors.
- `crates/geodesic_etc/tests/expression.rs`: implicit multiplication,
  supported functions, malformed/unsupported syntax, cyclic expansion,
  zero weights, extraversion, and recoverable formula singularity.
- `crates/geodesic_core/src/construction/tests/straight.rs`:
  dynamic three-vertex recomputation, all extraversions, near-collinear
  undefined/recovery behavior, unknown IDs, formula singularity, and cyclic
  archive expansion.
- `crates/geodesic_io/src/tests.rs`: ETC form serialization, load-save-load
  determinism, preservation of dynamic and degenerate definitions, recovery
  after reload, and rejection of invalid old/noncentral forms.
- `crates/geodesic_gui/src/tests.rs`: command-bar validation and completion
  for `etc_center`.

These tests cover the supported pathways and selected failure modes. They do
not certify every indexed formula, every possible triangle, or the legal right
to redistribute the embedded archive.

## Limitations and Follow-up

This audit does not compare the archive with an independently obtained ETC
release, verify the source document's legal terms, or fill unsupported formula
vocabulary. It also does not treat missing numeric IDs or missing descriptions
as proof of source incompleteness. Any future data refresh must repeat the
hash, count, syntax, evaluation-probe, and rights review, and must obtain an
explicit rights decision before distribution.
