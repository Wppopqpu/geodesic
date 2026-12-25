//! Canvas tool input handling.
//!
//! [`parameters`] decides what the active tool expects next, [`click`] and
//! [`labels`] feed canvas and algebra-panel input into it, [`preview`] draws
//! pending points, [`intersection`] owns intersection picking, [`locus`]
//! evaluates cursor parameters on loci, [`naming`] reserves object labels, and
//! [`commands`] turns collected inputs into construction commands.

mod click;
mod commands;
mod intersection;
mod labels;
mod locus;
mod naming;
mod parameters;
mod preview;
mod tangent;

pub(super) use click::apply_tool_click;
pub(crate) use labels::apply_tool_label;
pub(super) use locus::locus_parameter;
pub(crate) use naming::{add_regular_polygon, next_tool_label, next_tool_labels};
pub(super) use parameters::tool_hover_target;
pub(super) use preview::tool_point_preview;
