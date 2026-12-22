//! Projection, selection, dragging, and painter output for the geometry canvas.

pub(crate) use geodesic_presentation::LOGICAL_PIXELS_PER_BP;
const MIN_POINT_RADIUS_PIXELS: f32 = 1.0;
const MAX_POINT_RADIUS_PIXELS: f32 = 9.0;
const POINT_SELECTION_RADIUS_PIXELS: f32 = 15.0;
const LINE_SELECTION_RADIUS_PIXELS: f32 = 3.0;
/// Extra radius in logical pixels drawn around a selected, previewed, or
/// tool-input point. The halo is additive, so it never scales with the style.
const SELECTION_EXTRA_PIXELS: f32 = 3.0;
/// Extra width in logical pixels for stroke halos. Curves need a bolder band
/// than point markers to read as a highlight.
const SELECTION_STROKE_EXTRA_PIXELS: f32 = 6.0;
/// Movement beyond this distance turns a secondary-button gesture into a drag,
/// matching `GeoGebra`'s distinction between a context click and a selection gesture.
const CONTEXT_MENU_DRAG_THRESHOLD_PIXELS: f32 = 4.0;
/// Pointer movement in logical pixels before a press on an object becomes a drag.
const DRAG_START_THRESHOLD_PIXELS: f32 = 4.0;
/// Keep panel resize strips and panel borders owned by the chrome, not the canvas.
const CANVAS_CHROME_GUTTER: f32 = 4.0;

mod drag;
mod extent;
mod hit;
mod input;
mod marking;
mod paint;
mod pointer;
mod preview;
mod selection;
mod tools;
mod view;
mod view_controls;

#[cfg(test)]
mod tests;

#[cfg(test)]
pub(crate) use hit::line_is_hit;
pub(crate) use hit::{line_width_pixels, point_radius_pixels_from_diameter};
#[cfg(test)]
pub(crate) use hit::{point_is_hit, point_radius_world, point_selection_radius_world};
pub(crate) use input::canvas_input;
pub(crate) use input::delete_selection;
#[cfg(test)]
pub(crate) use paint::preview_snapshot;
pub(crate) use paint::{draw_canvas, refresh_preview_snapshot};
pub(crate) use pointer::{CanvasPointer, TouchPointer, track_canvas_pointer};
pub(crate) use preview::paint_svg_preview;
pub(crate) use selection::caption_anchor;
#[cfg(test)]
pub(crate) use selection::{context_menu_alternatives, context_menu_is_click, context_menu_target};
pub(crate) use tools::{add_regular_polygon, apply_tool_label, next_tool_label, next_tool_labels};
#[cfg(test)]
pub(crate) use view::grid_step;
#[cfg(test)]
pub(crate) use view::{canvas_contains, clipped_line, next_zoom_scale};
pub(crate) use view_controls::{apply_view_requests, view_shortcuts};
