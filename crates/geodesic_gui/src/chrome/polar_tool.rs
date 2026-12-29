//! Mode selection for the unified polar tool's conic-to-conic branch.

use bevy_egui::egui;

use super::{glass, touch};
use crate::canvas::next_tool_label;
use crate::geodesic_core::{GeoCommand, PolarConicMode};
use crate::state::{ActiveTool, GuiState, TOUCH_TARGET, UiPlatform};

pub(super) fn show_polar_window(
    context: &egui::Context,
    state: &mut GuiState,
    platform: UiPlatform,
) {
    if state.active_tool != ActiveTool::Polar || state.polar_conic_pending.is_none() {
        return;
    }
    let id = egui::Id::new("polar_conic_window");
    let mut window = egui::Window::new(state.text("conic-polarity"))
        .id(id)
        .frame(super::glass_window_frame(context))
        .resizable(false)
        .collapsible(false)
        .default_pos(touch::window_default_pos(platform));
    if platform.touch {
        window = window.constrain_to(touch::available_rect(context, platform));
    }
    glass::window_backdrop(context, id, window, |ui| {
        ui.label(state.text("choose-conic-polarity"));
        let polar_lines = state.text("polar-lines-target-conic");
        let pole_locus = state.text("pole-locus-target-tangents");
        ui.radio_value(
            &mut state.polar_conic_mode,
            PolarConicMode::PolarLines,
            polar_lines,
        );
        ui.radio_value(
            &mut state.polar_conic_mode,
            PolarConicMode::PoleLocus,
            pole_locus,
        );
        ui.separator();
        ui.horizontal(|ui| {
            if ui.button(state.text("cancel")).clicked() {
                cancel_polar(state);
            }
            if ui.button(state.text("create")).clicked() {
                create_polar_conic(state);
            }
        });
        if platform.touch {
            ui.allocate_space(egui::vec2(0.0, TOUCH_TARGET.min(8.0)));
        }
    });
}

fn cancel_polar(state: &mut GuiState) {
    state.polar_conic_pending = None;
    state.select_tool(ActiveTool::Move);
}

fn create_polar_conic(state: &mut GuiState) {
    let Some((reference, target)) = state.polar_conic_pending.clone() else {
        return;
    };
    let Some(label) = next_tool_label(&state.project.construction, ActiveTool::Polar) else {
        state.set_error(state.text("unable-create-label"));
        return;
    };
    let mode = state.polar_conic_mode;
    match state.project.construction.apply(GeoCommand::AddPolarConic {
        label: label.clone(),
        reference,
        target,
        mode,
    }) {
        Ok(()) => {
            state.polar_conic_pending = None;
            state.select_only(label.clone());
            state.set_info(state.text_args("created-polar-conic", &[("label", label.to_string())]));
            state.sync_lisp_draft();
            state.select_tool(ActiveTool::Move);
        }
        Err(error) => {
            state.set_error(state.text_args("error-prefix", &[("error", error.to_string())]));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::geodesic_core::{GeoCommand, Label, ProjectivePoint};

    fn label(value: &str) -> Label {
        Label::parse(value).expect("test label")
    }

    #[test]
    fn confirm_creates_one_polar_conic_definition() {
        let mut state = GuiState::default();
        for (name, x) in [("O", 0.0), ("R", 2.0), ("T", 1.0)] {
            state
                .project
                .construction
                .apply(GeoCommand::AddPoint {
                    label: label(name),
                    point: ProjectivePoint::real_affine(x, 0.0),
                })
                .expect("point");
        }
        state
            .project
            .construction
            .apply(GeoCommand::AddCircleCenterPoint {
                label: label("reference"),
                center: label("O"),
                point: label("R"),
            })
            .expect("reference");
        state
            .project
            .construction
            .apply(GeoCommand::AddCircleCenterPoint {
                label: label("target"),
                center: label("O"),
                point: label("T"),
            })
            .expect("target");
        state.polar_conic_pending = Some((label("reference"), label("target")));
        create_polar_conic(&mut state);
        assert!(
            state
                .project
                .construction
                .definitions()
                .any(|(_, definition)| matches!(
                    definition,
                    crate::geodesic_core::ObjectDefinition::PolarConic { .. }
                )),
        );
    }

    #[test]
    fn cancel_discards_pending_polar_conic() {
        let mut state = GuiState {
            active_tool: ActiveTool::Polar,
            polar_conic_pending: Some((label("reference"), label("target"))),
            ..GuiState::default()
        };
        cancel_polar(&mut state);
        assert_eq!(state.active_tool, ActiveTool::Move);
        assert!(state.polar_conic_pending.is_none());
        assert_eq!(state.project.construction.definitions().count(), 0);
    }
}
