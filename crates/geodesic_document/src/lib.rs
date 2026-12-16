//! In-memory project document model, style semantics, and visual constants.
//!
//! This crate owns what a Geodesic project *is* once parsed: the construction,
//! scripts, styles, presets, and captions. File formats and import adapters
//! live in `geodesic_io`.
#![forbid(unsafe_code)]

pub mod flandre;
mod model;
mod style;

pub use model::{
    CompatibilityPlaceholder, CompatibilityReport, LinePattern, ObjectStyle, PointShape, Project,
    ProjectError, Script, StyleBinding, StyleCategory,
};
pub use style::{
    apply_command, delete_style_preset, effective_style, rename_style_preset,
    resolved_style_preset, validate_style_references,
};
