//! Presentation math shared by the Bevy canvas and the SVG exporter.
//!
//! The crate converts between world units, logical pixels, and PostScript
//! points, and lays out axis tick labels. It deliberately knows nothing about
//! the document model or about either renderer.
#![forbid(unsafe_code)]

mod fonts;
mod view;

pub use fonts::TEX_GYRE_DEJAVU_MATH;
pub use view::{
    AxisLabel, Bounds2, CanvasChrome, LOGICAL_PIXELS_PER_BP, LabelArea, ViewSpec, axis_labels,
    clip_segment, format_coordinate, grid_step, nice_step,
};
