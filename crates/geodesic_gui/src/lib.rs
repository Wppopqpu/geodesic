//! Native Bevy canvas and `egui` application chrome.
#![forbid(unsafe_code)]
#![cfg_attr(dylint_lib = "perfectionist", feature(register_tool))]
#![cfg_attr(dylint_lib = "perfectionist", register_tool(perfectionist))]

#[cfg(target_os = "android")]
pub(crate) use geodesic_core;
#[cfg(not(target_os = "android"))]
pub(crate) use geodesic_desktop_shared::{
    geodesic_core, geodesic_document, geodesic_etc, geodesic_io, geodesic_presentation,
    geodesic_svg,
};
#[cfg(target_os = "android")]
pub(crate) use geodesic_document;
#[cfg(target_os = "android")]
pub(crate) use geodesic_etc;
#[cfg(target_os = "android")]
pub(crate) use geodesic_io;
#[cfg(target_os = "android")]
pub(crate) use geodesic_presentation;
#[cfg(target_os = "android")]
pub(crate) use geodesic_svg;

mod app;
mod assets;
mod autosave;
mod canvas;
mod chrome;
mod command;
mod document;
#[cfg(not(target_os = "android"))]
mod file_desktop;
mod file_service;
mod fonts;
mod glass;
mod history;
mod lifecycle;
mod localization;
mod math;
mod pane;
mod path_renderer;
mod presentation;
mod recovery_storage;
mod soft_keyboard;
mod state;
mod tool;
mod workspace;

#[cfg(test)]
#[path = "tests.rs"]
mod gui_tests;

#[cfg(test)]
mod render_tests;

#[cfg(test)]
mod performance_tests;

#[cfg(test)]
mod recovery_performance_tests;

#[cfg(test)]
pub(crate) use crate::geodesic_presentation::format_coordinate;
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
pub(crate) use presentation::{clamp_label_position, hex_color, rgb, submit_command};
#[cfg(test)]
pub(crate) use state::GuiState;

pub use file_service::{
    ExportFormat, FileBackend, FileKind, FileLocation, FileOutcome, FileRequest, FileTarget,
};
pub use lifecycle::{
    request_autosave, request_autosave_and_wait, request_back, set_back_leave_handler,
};
pub use presentation::set_system_theme_hint;
pub use recovery_storage::{RecoveryStore, read_recovery_files, write_recovery_atomically};
pub use soft_keyboard::{
    CommandKey, push_command_key, push_command_text, set_keyboard_inset, set_soft_keyboard_handler,
    set_text_input_handler,
};

/// Runs the desktop canvas and application chrome with the platform's default
/// file backend.
pub fn run() {
    #[cfg(not(target_os = "android"))]
    app::run(Box::new(file_desktop::DesktopFileBackend::default()));
    #[cfg(target_os = "android")]
    app::run(Box::new(file_service::UnavailableFileBackend::default()));
}

/// Runs the canvas and chrome with an adapter-provided file backend.
///
/// Android passes its Storage Access Framework backend from
/// `geodesic_android`; the GUI itself never talks to the platform.
pub fn run_with_file_backend(backend: impl FileBackend + 'static) {
    app::run(Box::new(backend));
}
