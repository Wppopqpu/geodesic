//! Versioned S-expression persistence and read-only `GeoGebra` import reporting.
//!
//! The document model itself lives in `geodesic_document`; this crate only
//! turns documents into text and back, and imports foreign archives.
#![forbid(unsafe_code)]
#![cfg_attr(dylint_lib = "perfectionist", feature(register_tool))]
#![cfg_attr(dylint_lib = "perfectionist", register_tool(perfectionist))]

mod format;
mod ggb;

#[cfg(test)]
mod tests;

pub use format::{load, save};
pub use ggb::{ImportError, import_ggb};

/// Current native document schema version.
///
/// Version 22 stores remaining tangent definitions; version 21 stores conic-to-conic polarity definitions; version 20 stores tangent-at-point definitions; version 19 stores point-tangent branch state; version 18 stores pole,
/// polar, and tangent-point definitions; version 17 stores common-tangent branch state; version 16 stores canonical
/// tangent definitions; version 15 stores shared intersection views; version 14
/// stores intersection branch anchors; version 13 adds ETC
/// extraversions; version 12 adds diameter circles and
/// perpendicular feet; version 11 adds persisted canvas display settings;
/// version 8 adds general conic
/// constructions and centers; version 7 adds remaining-intersection
/// definitions; version 6 adds object visibility; version 5 adds explicit
/// point-trajectory marks; version 4 adds LaTeX captions; version 3 stores
/// point diameters and line widths independently in PostScript points;
/// versions 1 and 2 used one shared size value.
pub const SCHEMA_VERSION: u32 = 22;
