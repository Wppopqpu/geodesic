//! In-memory project document model, style semantics, and visual constants.
//!
//! This crate owns what a Geodesic project *is* once parsed: the construction,
//! scripts, styles, presets, and captions. File formats and import adapters
//! live in `geodesic_io`.
#![forbid(unsafe_code)]

pub mod flandre;
mod mark;
mod model;
mod style;

pub use mark::{
    MarkCommand, MarkError, MarkKey, MarkKind, MarkOrigin, MarkRelation, MarkRow,
    apply_mark_command, automatic_marks, automatic_tangency_marks, mark_rows, marked_intersections,
    marked_tangents, merged_marks, validate_marks,
};
pub use model::{
    CanvasSettings, CompatibilityPlaceholder, CompatibilityReport, LinePattern, ObjectStyle,
    PointShape, Project, ProjectError, Script, StyleBinding, StyleCategory,
    prune_removed_object_data, validate_visibility,
};
pub use style::{
    apply_command, delete_style_preset, effective_style, rename_style_preset,
    resolved_style_preset, validate_style_references,
};
