# Asset manifest

## TeX Gyre DejaVu Math

The math face used by the algebra panel, canvas captions, and SVG caption
export.

- **Source:** CTAN `fonts/tex-gyre-math/opentype/texgyredejavu-math.otf`,
  <https://mirrors.ctan.org/fonts/tex-gyre-math/opentype/texgyredejavu-math.otf>
- **CTAN package:** `tex-gyre-math-dejavu`, version 1.106 (2016-05-19)
- **License:** GUST Font License (GFL); see
  <https://www.gust.org.pl/projects/e-foundry/licenses>
- **Copyright notice:** © 2016 B. Jackowski, P. Strzelczyk and P. Pianowski
- **Purpose:** OpenType math metrics and outlines for LaTeX typesetting.

| Geodesic file | SHA-256 |
| --- | --- |
| `fonts/texgyredejavu-math.otf` | `ba91f8855fbaf58b6be6bd385b9342828cf72061f90abe1e69fe9d2cb0514bac` |

## Toolbar icons

Toolbar icons are not external assets. They are vector drawings generated at
runtime from the geodesic sources in `crates/geodesic_gui/icons/`.

## Encyclopedia of Triangle Centers

Triangle-center data used by `geodesic_etc`.

- **Source:** Clark Kimberling, *Encyclopedia of Triangle Centers* (ETC),
  <https://faculty.evansville.edu/ck6/encyclopedia/etc.html>
- **Derived data:** `etc_centers.zip` is generated
  from a compiled ETC center document. It is not a verbatim ETC asset.
- **Attribution:** Center ids, names, formulas, and descriptions are Clark
  Kimberling's ETC material.
- **Use:** Redistribution rights unverified; see
  `docs/reports/etc-data-quality-and-rights.md`. The Geodesic license does not
  grant rights to this third-party data.
- **Regenerate:** `cargo run -p geodesic_etc --example generate_archive -- <input.json> <output.zip>`

| Geodesic file | SHA-256 |
| --- | --- |
| `etc_centers.zip` | `35704b36b30fd33851e8682c0b9d16eb438d0f8a01a7065bc9818cb9404151f2` |
