//! Native file dialogs for opening, saving, and exporting project files.
//!
//! Desktop platforms use `rfd`. Android has no `rfd` backend, so every dialog
//! returns `None` for now; Storage Access Framework (SAF) support is the next
//! step.

use std::path::PathBuf;

/// Asks the user for a project or `GeoGebra` archive to open.
#[cfg(not(target_os = "android"))]
pub(crate) fn open_project() -> Option<PathBuf> {
    rfd::FileDialog::new()
        .add_filter("Geodesic project", &[crate::document::PROJECT_EXTENSION])
        .add_filter("GeoGebra archive", &["ggb"])
        .pick_file()
}

/// Asks the user where to save the project.
#[cfg(not(target_os = "android"))]
pub(crate) fn save_project(default_file_name: &str) -> Option<PathBuf> {
    rfd::FileDialog::new()
        .add_filter("Geodesic project", &[crate::document::PROJECT_EXTENSION])
        .set_file_name(default_file_name)
        .save_file()
}

/// Asks the user where to export the SVG rendering.
#[cfg(not(target_os = "android"))]
pub(crate) fn export_svg() -> Option<PathBuf> {
    rfd::FileDialog::new()
        .add_filter("Scalable Vector Graphics", &["svg"])
        .set_file_name("untitled.svg")
        .save_file()
}

/// Android has no native dialog backend yet; SAF support is the next step.
#[cfg(target_os = "android")]
pub(crate) fn open_project() -> Option<PathBuf> {
    None
}

/// Android has no native dialog backend yet; SAF support is the next step.
#[cfg(target_os = "android")]
pub(crate) fn save_project(_default_file_name: &str) -> Option<PathBuf> {
    None
}

/// Android has no native dialog backend yet; SAF support is the next step.
#[cfg(target_os = "android")]
pub(crate) fn export_svg() -> Option<PathBuf> {
    None
}
