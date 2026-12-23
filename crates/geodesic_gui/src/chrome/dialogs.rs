use bevy_egui::egui;

use crate::state::{AboutDialog, ActiveTool, GuiState};

pub(super) fn show_attribution_window(
    context: &egui::Context,
    about_dialog: &mut Option<AboutDialog>,
) {
    if about_dialog.is_none() {
        return;
    }
    let mut open = true;
    egui::Window::new("About Geodesic")
        .open(&mut open)
        .resizable(false)
        .show(context, |ui| {
            ui.heading("Geodesic");
            ui.label("Real affine canvas · complex projective kernel");
            ui.separator();
            ui.small("Full asset provenance and checksums: assets/ASSET_MANIFEST.md");
        });
    if !open {
        *about_dialog = None;
    }
}

pub(super) fn show_regular_polygon_dialog(context: &egui::Context, state: &mut GuiState) {
    if let Some((first, second)) = state.regular_polygon_input.clone() {
        let mut submit = false;
        let mut cancel = false;
        egui::Window::new("Regular polygon")
            .collapsible(false)
            .resizable(false)
            .show(context, |ui| {
                ui.add(
                    egui::Slider::new(&mut state.regular_polygon_sides, 3..=10_000)
                        .text("Vertices"),
                );
                ui.horizontal(|ui| {
                    submit = ui.button("Create").clicked();
                    cancel = ui.button("Cancel").clicked();
                });
            });
        if submit && state.project_is_editable() {
            if let Some(label) = crate::canvas::next_tool_label(
                &state.project.construction,
                ActiveTool::RegularPolygon,
            ) {
                let sides = state.regular_polygon_sides;
                match crate::canvas::add_regular_polygon(
                    &mut state.project.construction,
                    &label,
                    &first,
                    &second,
                    sides,
                ) {
                    Ok(vertices) => {
                        state.select_only(label.clone());
                        state.message = format!(
                            "created regular polygon {label} with {} vertex points",
                            vertices.len(),
                        );
                        state.sync_lisp_draft();
                    }
                    Err(error) => state.message = format!("error: {error}"),
                }
            }
            state.regular_polygon_input = None;
        } else if cancel {
            state.regular_polygon_input = None;
        }
    }
}
