//! Floating controls for the rotation tools.

use bevy_egui::egui;

use super::{glass, touch};
use crate::state::{ActiveTool, GuiState, SimilaritySourceChoice, UiPlatform};

/// Shows the point-sequence selector while a rotation tool is active.
pub(super) fn show_similarity_window(
    context: &egui::Context,
    state: &mut GuiState,
    platform: UiPlatform,
) {
    if state.active_tool != ActiveTool::Rotate {
        return;
    }
    let id = egui::Id::new("similarity_window");
    glass::window_backdrop(context, id);
    let mut window = egui::Window::new("Rotation input")
        .id(id)
        .frame(super::glass_window_frame(context))
        .resizable(false)
        .collapsible(true)
        .default_pos(touch::window_default_pos(platform));
    if platform.touch {
        window = window.constrain_to(touch::available_rect(context, platform));
    }
    window.show(context, |ui| {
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
