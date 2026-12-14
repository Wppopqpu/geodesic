//! Versioned S-expression persistence and read-only `GeoGebra` import reporting.
#![forbid(unsafe_code)]

pub mod flandre;
mod format;
mod ggb;
mod model;
mod style;

#[cfg(test)]
mod tests;

pub use format::{load, save};
pub use ggb::import_ggb;
pub use model::{
    CompatibilityPlaceholder, CompatibilityReport, LinePattern, ObjectStyle, PointShape, Project,
    ProjectError, Script, StyleBinding, StyleCategory,
};
pub use style::{
    apply_command, delete_style_preset, effective_style, rename_style_preset, resolved_style_preset,
};

/// Current native document schema version.
///
/// Version 3 stores point diameters and line widths independently in
/// PostScript points; versions 1 and 2 used one shared size value.
pub const SCHEMA_VERSION: u32 = 3;
