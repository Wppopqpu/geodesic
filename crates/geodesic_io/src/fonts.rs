//! Embedded font assets shared by the GUI and SVG adapters.

/// `TeX Gyre DejaVu Math` OpenType bytes.
///
/// Both the GUI and the SVG exporter build their math face from these bytes,
/// so the two renderers use one embedded font. Source, license, and checksum
/// are recorded in `assets/ASSET_MANIFEST.md`.
pub const TEX_GYRE_DEJAVU_MATH: &[u8] =
    include_bytes!("../../../assets/fonts/texgyredejavu-math.otf");
