//! Native Bevy canvas and `egui` application chrome.
#![forbid(unsafe_code)]

use bevy::prelude::bevy_main;

mod app;
mod canvas;
mod chrome;
mod command;
mod document;
mod fonts;
mod math;
mod path_renderer;
mod presentation;
mod state;

#[cfg(test)]
#[path = "tests.rs"]
mod gui_tests;

#[cfg(test)]
mod render_tests;

#[cfg(test)]
pub(crate) use canvas::{
    canvas_contains, clipped_line, grid_step, line_is_hit, next_zoom_scale, point_is_hit,
    point_radius_pixels_from_diameter, point_radius_world, point_selection_radius_world,
};
#[cfg(test)]
pub(crate) use command::{
    command_completions, command_hint, execute_command, execute_project_command, history_next,
    history_previous, replace_completion,
};
#[cfg(test)]
pub(crate) use geodesic_presentation::format_coordinate;
#[cfg(test)]
pub(crate) use presentation::{clamp_label_position, hex_color, rgb, submit_command};
#[cfg(test)]
pub(crate) use state::GuiState;

/// Runs the desktop canvas and application chrome.
pub fn run() {
    app::run();
}

/// Process entry point. On Android this is the `cdylib` entry invoked by the
/// game activity; on desktop the binary calls [`run`] directly.
#[bevy_main]
pub fn main() {
    run();
}
