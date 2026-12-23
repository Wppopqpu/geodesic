use bevy_egui::egui;

use super::{glass, touch};
use crate::state::{AboutDialog, ActiveTool, GuiState, UiPlatform};

pub(super) fn show_attribution_window(
    context: &egui::Context,
    about_dialog: &mut Option<AboutDialog>,
    platform: UiPlatform,
) {
    if about_dialog.is_none() {
        return;
    }
    let mut open = true;
    let mut close_requested = false;
    let id = egui::Id::new("about_window");
    glass::window_backdrop(context, id);
    let mut window = egui::Window::new("About Geodesic")
        .id(id)
        .frame(super::glass_window_frame(context))
        .resizable(false);
    if platform.touch {
        // The title-bar close glyph stays text-sized in egui, so touch drops
        // it and gets a full-size Close button inside the window instead.
        window = window.constrain_to(touch::available_rect(context, platform));
    } else {
        window = window.open(&mut open);
    }
    window.show(context, |ui| {
        ui.heading("Geodesic");
        ui.label("Real affine canvas · complex projective kernel");
        ui.separator();
        ui.small("Full asset provenance and checksums: assets/ASSET_MANIFEST.md");
        if platform.touch && ui.button("Close").clicked() {
            close_requested = true;
        }
    });
    if !open || close_requested {
        *about_dialog = None;
    }
}

pub(super) fn show_regular_polygon_dialog(
    context: &egui::Context,
    state: &mut GuiState,
    platform: UiPlatform,
) {
    let Some((first, second)) = state.regular_polygon_input.clone() else {
        return;
    };
    let (mut submit, mut cancel) = (false, false);
    let id = egui::Id::new("regular_polygon_window");
    glass::window_backdrop(context, id);
    let mut window = egui::Window::new("Regular polygon")
        .id(id)
        .frame(super::glass_window_frame(context))
        .collapsible(false)
        .resizable(false);
    if platform.touch {
        window = window.constrain_to(touch::available_rect(context, platform));
    }
    window.show(context, |ui| {
        ui.add(egui::Slider::new(&mut state.regular_polygon_sides, 3..=10_000).text("Vertices"));
        ui.horizontal(|ui| {
            submit = ui.button("Create").clicked();
            cancel = ui.button("Cancel").clicked();
        });
    });
    if submit && state.project_is_editable() {
        create_regular_polygon(state, &first, &second);
        state.regular_polygon_input = None;
    } else if cancel {
        state.regular_polygon_input = None;
    }
}

/// Builds the requested polygon and reports the outcome in the message bar.
fn create_regular_polygon(
    state: &mut GuiState,
    first: &geodesic_core::Label,
    second: &geodesic_core::Label,
) {
    let Some(label) =
        crate::canvas::next_tool_label(&state.project.construction, ActiveTool::RegularPolygon)
    else {
        return;
    };
    let sides = state.regular_polygon_sides;
    match crate::canvas::add_regular_polygon(
        &mut state.project.construction,
        &label,
        first,
        second,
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
