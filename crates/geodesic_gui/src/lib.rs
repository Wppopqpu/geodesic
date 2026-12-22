//! Native Bevy canvas and `egui` application chrome.
#![forbid(unsafe_code)]

mod app;
mod canvas;
mod chrome;
mod command;
mod document;
mod file_dialog;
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

pub use presentation::set_system_theme_hint;

/// Runs the desktop canvas and application chrome.
pub fn run() {
    app::run();
}
