//! Floating controls for the rotation tools.

use bevy_egui::egui;

use crate::state::{ActiveTool, GuiState, SimilaritySourceChoice};

/// Shows the point-sequence selector while a rotation tool is active.
pub(super) fn show_similarity_window(context: &egui::Context, state: &mut GuiState) {
    if state.active_tool != ActiveTool::Rotate {
        return;
    }
    egui::Window::new("Rotation input")
        .resizable(false)
        .collapsible(false)
        .default_pos(egui::pos2(12.0, 48.0))
        .show(context, |ui| {
            let mut choice = state.similarity_source;
            ui.radio_value(
                &mut choice,
                SimilaritySourceChoice::CenterPair,
                "Center and one point pair",
            );
            ui.radio_value(
                &mut choice,
                SimilaritySourceChoice::TwoPairs,
                "Two point pairs",
            );
            if choice != state.similarity_source {
                state.similarity_source = choice;
                state.tool_inputs.clear();
            }
            ui.separator();
            match state.similarity_source {
                SimilaritySourceChoice::CenterPair => {
                    ui.weak("Click the object, the center, a source point, and its image.")
                }
                SimilaritySourceChoice::TwoPairs => {
                    ui.weak("Click the object, then source and image points for two pairs.")
                }
            };
        });
}
