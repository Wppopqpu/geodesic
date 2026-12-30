use crate::geodesic_core::{GeoCommand, Label, LocusParameter, ProjectivePoint};
use bevy::prelude::*;

use crate::state::{ActiveTool, GuiState};

use super::super::selection::{canvas_candidates, select_canvas_point};
use super::commands::finish_generic_tool;
use super::intersection::{
    apply_intersection_click, best_intersection_pair, create_closest_intersection,
    is_intersectable, select_canvas_conic, select_point_input,
};
use super::locus::{locus_parameter, select_canvas_point_path, select_canvas_supporting_locus};
use super::naming::{next_prefixed_labels, next_tool_label};
use super::parameters::{
    NextParameter, accepts_parameter, next_parameter, required_inputs, select_transformable_object,
};
use super::tangent::apply_tangent_click;

pub(in crate::canvas) fn apply_tool_click(
    state: &mut GuiState,
    world: Vec2,
    camera_scale: f32,
    alt: bool,
) {
    if state.active_tool == ActiveTool::RegularPolygon && state.tool_inputs.len() >= 2 {
        return;
    }
    if state.active_tool == ActiveTool::EtcCenter && state.etc_browser.open {
        return;
    }
    if state.active_tool == ActiveTool::Point {
        apply_point_click(state, world, camera_scale);
        return;
    }
    if state.active_tool == ActiveTool::Intersection {
        apply_intersection_click(state, world, camera_scale);
        return;
    }
    if state.active_tool == ActiveTool::Tangent {
        apply_tangent_click(state, world, camera_scale);
        return;
    }
    if state.active_tool == ActiveTool::Midpoint
        && state.tool_inputs.is_empty()
        && select_canvas_point(&state.project, world, camera_scale, state.selection_radius)
            .is_none()
        && let Some(conic) = select_canvas_conic(state, world, camera_scale)
    {
        create_conic_center(state, conic);
        return;
    }
    let parameter = next_parameter(state);
    let Some(input) = select_tool_input(state, world, camera_scale, alt, parameter) else {
        state.set_info(state.localized_tool_hint());
        return;
    };
    if state.active_tool == ActiveTool::FilledPolygon {
        apply_filled_polygon_input(state, input);
        return;
    }
    collect_tool_input(state, input, world);
}

/// The next tool input under the cursor, according to what the tool expects.
fn select_tool_input(
    state: &GuiState,
    world: Vec2,
    camera_scale: f32,
    alt: bool,
    parameter: NextParameter,
) -> Option<Label> {
    if state.active_tool == ActiveTool::PointOnLocus {
        select_canvas_point_path(&state.project, world, camera_scale, state.selection_radius)
    } else if parameter == NextParameter::PolarSource {
        select_polar_source(state, world, camera_scale)
    } else if parameter == NextParameter::SupportingLocus {
        select_canvas_supporting_locus(&state.project, world, camera_scale, state.selection_radius)
    } else if parameter == NextParameter::Conic {
        select_canvas_conic(state, world, camera_scale)
    } else if parameter == NextParameter::Transformable {
        select_transformable_object(state, world, camera_scale)
    } else {
        select_point_input(
            state,
            world,
            camera_scale,
            alt && state.active_tool != ActiveTool::EtcCenter,
        )
    }
}

/// Selects the first input of the unified polar tool without requiring Alt.
fn select_polar_source(state: &GuiState, world: Vec2, camera_scale: f32) -> Option<Label> {
    let snapshot = state.project.construction.evaluate().ok()?;
    canvas_candidates(&state.project, world, camera_scale, state.selection_radius)
        .into_iter()
        .find(|label| accepts_parameter(state, &snapshot, label, NextParameter::PolarSource, false))
}

/// Collects one vertex of a filled polygon, closing it at the first vertex.
fn apply_filled_polygon_input(state: &mut GuiState, input: Label) {
    if state.tool_inputs.first() == Some(&input) && state.tool_inputs.len() >= 3 {
        let vertices = std::mem::take(&mut state.tool_inputs);
        let Some(label) = next_tool_label(&state.project.construction, state.active_tool) else {
            state.set_error(state.text("unable-create-label"));
            return;
        };
        match state
            .project
            .construction
            .apply(GeoCommand::AddFilledPolygon {
                label: label.clone(),
                vertices,
            }) {
            Ok(()) => {
                state.select_only(label.clone());
                state.set_info(state.text_args(
                    "created-object",
                    &[
                        ("kind", state.text("regular-polygon")),
                        ("label", label.to_string()),
                    ],
                ));
                state.sync_lisp_draft();
            }
            Err(error) => state.set_error(state.error_detail(&error)),
        }
    } else if state.tool_inputs.contains(&input) {
        state.set_info(state.text("select-new-vertex"));
    } else {
        state.tool_inputs.push(input);
        state.set_info(state.text("select-another-vertex"));
    }
}

/// Finishes the construction once its inputs are collected.
pub(super) fn collect_tool_input(state: &mut GuiState, input: Label, world: Vec2) {
    if state.active_tool == ActiveTool::EtcCenter && state.tool_inputs.contains(&input) {
        state.set_info(state.text("select-different-vertex"));
        return;
    }
    state.tool_inputs.push(input);
    finish_collected_inputs(state, world);
}

pub(super) fn finish_collected_inputs(state: &mut GuiState, world: Vec2) {
    let expected = required_inputs(state);
    if state.tool_inputs.len() < expected {
        state.set_info(state.localized_tool_hint());
        return;
    }
    if state.active_tool == ActiveTool::EtcCenter {
        state.etc_browser.open_for(state.workspace.active_id());
        return;
    }
    let inputs = if state.active_tool == ActiveTool::RegularPolygon {
        state.tool_inputs.clone()
    } else {
        std::mem::take(&mut state.tool_inputs)
    };
    finish_generic_tool(state, &inputs, world);
}

/// The Point tool: free on empty canvas, constrained on a locus, or an
/// intersection at a crossing.
fn apply_point_click(state: &mut GuiState, world: Vec2, camera_scale: f32) {
    if let Some(existing) =
        select_canvas_point(&state.project, world, camera_scale, state.selection_radius)
    {
        state.set_info(state.text_args("point-already-exists", &[("label", existing.to_string())]));
        return;
    }
    let snapshot = state.project.construction.evaluate().ok();
    let candidates: Vec<_> =
        canvas_candidates(&state.project, world, camera_scale, state.selection_radius)
            .into_iter()
            .filter(|label| {
                snapshot
                    .as_ref()
                    .is_some_and(|snapshot| is_intersectable(snapshot, label))
            })
            .collect();
    if let Some(snapshot) = &snapshot
        && let Some((first, second)) = best_intersection_pair(snapshot, &candidates)
    {
        create_closest_intersection(state, first, second, world);
        return;
    }
    if let Some(locus) =
        select_canvas_point_path(&state.project, world, camera_scale, state.selection_radius)
    {
        create_point_on_locus(state, locus, world);
        return;
    }
    let Some(label) = next_tool_label(&state.project.construction, ActiveTool::Point) else {
        state.set_error(state.text("unable-create-label"));
        return;
    };
    match state.project.construction.apply(GeoCommand::AddPoint {
        label: label.clone(),
        point: ProjectivePoint::real_affine(f64::from(world.x), f64::from(world.y)),
    }) {
        Ok(()) => {
            state.select_only(label.clone());
            state.set_info(state.text_args(
                "created-object",
                &[
                    ("kind", state.text("tool-name-point")),
                    ("label", label.to_string()),
                ],
            ));
            state.sync_lisp_draft();
        }
        Err(error) => state.set_error(state.error_detail(&error)),
    }
}

/// Creates a point constrained to a locus at the clicked parameter.
fn create_point_on_locus(state: &mut GuiState, locus: Label, world: Vec2) {
    let Some(parameter) = locus_parameter(&state.project.construction, &locus, world) else {
        state.set_error(state.text("error-point-on-locus-unsupported"));
        return;
    };
    let Some(label) = next_tool_label(&state.project.construction, ActiveTool::PointOnLocus) else {
        state.set_error(state.text("unable-create-label"));
        return;
    };
    match state
        .project
        .construction
        .apply(GeoCommand::AddPointOnLocus {
            label: label.clone(),
            locus,
            parameter: LocusParameter::real(parameter),
        }) {
        Ok(()) => {
            state.select_only(label.clone());
            state.set_info(state.text_args(
                "created-object",
                &[
                    ("kind", state.text("tool-name-point-on-object")),
                    ("label", label.to_string()),
                ],
            ));
            state.sync_lisp_draft();
        }
        Err(error) => state.set_error(state.error_detail(&error)),
    }
}

/// Creates the center of a conic.
pub(super) fn create_conic_center(state: &mut GuiState, conic: Label) {
    let Some(label) = next_prefixed_labels(&state.project.construction, "center", 1)
        .and_then(|labels| labels.first().cloned())
    else {
        state.set_error(state.text("unable-create-label"));
        return;
    };
    match state
        .project
        .construction
        .apply(GeoCommand::AddConicCenter {
            label: label.clone(),
            conic,
        }) {
        Ok(()) => {
            state.select_only(label.clone());
            state.set_info(state.text_args(
                "created-object",
                &[
                    ("kind", state.text("object-kind-center")),
                    ("label", label.to_string()),
                ],
            ));
            state.sync_lisp_draft();
        }
        Err(error) => state.set_error(state.error_detail(&error)),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn polar_state() -> GuiState {
        let mut state = GuiState::default();
        state.replace_project(
            crate::geodesic_io::load(
                "(geodesic 21 \
                  (point P 0 0) \
                  (point L1 1 0) (point L2 1 2) (line_through axis L1 L2) \
                  (point O 4 0) (point A 5 0) (circle_center_point C O A) \
                  (hide L1) (hide L2) (hide O) (hide A))",
            )
            .expect("polar project"),
        );
        state.select_tool(ActiveTool::Polar);
        state
    }

    #[test]
    fn polar_tool_selects_a_point_as_its_first_input() {
        let mut state = polar_state();
        apply_tool_click(&mut state, Vec2::ZERO, 0.01, false);
        assert_eq!(state.tool_inputs, [Label::parse("P").expect("label")]);
    }

    #[test]
    fn polar_tool_selects_a_line_as_its_first_input_without_alt() {
        let mut state = polar_state();
        apply_tool_click(&mut state, Vec2::new(1.0, 1.0), 0.01, false);
        assert_eq!(state.tool_inputs, [Label::parse("axis").expect("label")]);
    }

    #[test]
    fn polar_tool_selects_a_conic_as_its_first_input() {
        let mut state = polar_state();
        apply_tool_click(&mut state, Vec2::new(5.0, 0.0), 0.01, false);
        assert_eq!(state.tool_inputs, [Label::parse("C").expect("label")]);
    }

    #[test]
    fn etc_tool_opens_browser_after_three_canvas_points() {
        let mut state = GuiState::default();
        state.replace_project(
            crate::geodesic_io::load("(geodesic 8 (point A 0 0) (point B 100 0) (point C 0 100))")
                .expect("project"),
        );
        state.select_tool(ActiveTool::EtcCenter);
        for point in [Vec2::ZERO, Vec2::new(100.0, 0.0), Vec2::new(0.0, 100.0)] {
            apply_tool_click(&mut state, point, 1.0, false);
        }
        assert!(state.etc_browser.open);
        assert_eq!(
            state
                .tool_inputs
                .iter()
                .map(Label::as_str)
                .collect::<Vec<_>>(),
            ["A", "B", "C"],
        );
    }
}
