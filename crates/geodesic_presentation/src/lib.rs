//! Presentation math shared by the Bevy canvas and the SVG exporter.
//!
//! The crate converts between world units, logical pixels, and PostScript
//! points, and lays out axis tick labels. It deliberately knows nothing about
//! the document model or about either renderer.
#![forbid(unsafe_code)]

mod fonts;
mod label;
mod view;

pub use fonts::TEX_GYRE_DEJAVU_MATH;
pub use label::{LabelCandidate, LabelDirection, place_labels};
pub use view::{
    AxisLabel, Bounds2, CAPTION_FONT_SIZE_PT, CAPTION_FONT_SIZE_PT_F32, CanvasChrome,
    LOGICAL_PIXELS_PER_BP, LabelArea, NORMAL_WORLD_PER_PIXEL, ViewSpec, axis_labels, clip_segment,
    format_coordinate, grid_step, nice_step,
};
