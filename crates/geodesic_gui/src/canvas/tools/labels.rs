use crate::geodesic_core::{GeometricObject, GeometrySnapshot, Label};
use bevy::prelude::*;

use crate::state::{ActiveTool, GuiState};

use super::click::{collect_tool_input, create_conic_center, create_polygon_area};
use super::intersection::{create_all_intersections, is_intersectable};
use super::parameters::{NextParameter, accepts_parameter, is_area_target, next_parameter};
use super::tangent::create_all_tangents;

/// Applies an object chosen from the algebra panel as the tool's next input.
pub(crate) fn apply_tool_label(state: &mut GuiState, label: Label, alt: bool) {
    let Ok(snapshot) = state.project.construction.evaluate() else {
        return;
    };
    match state.active_tool {
        ActiveTool::Move => state.select_only(label),
        ActiveTool::Visibility => state.toggle_visibility(&label),
        ActiveTool::Mark | ActiveTool::Point => {
            "this tool takes its input from the canvas".clone_into(&mut state.message);
        }
        ActiveTool::Intersection => apply_intersection_label(state, &snapshot, label),
        ActiveTool::Tangent => apply_tangent_label(state, &snapshot, label),
        ActiveTool::Midpoint if state.tool_inputs.is_empty() => {
            apply_midpoint_label(state, &snapshot, label, alt);
        }
        ActiveTool::PolygonArea => {
            if is_area_target(state, &label) {
                create_polygon_area(state, label);
            }
        }
        ActiveTool::FilledPolygon => apply_filled_polygon_label(state, &snapshot, label, alt),
        _ => apply_generic_label(state, &snapshot, label, alt),
    }
}

fn apply_tangent_label(state: &mut GuiState, snapshot: &GeometrySnapshot, label: Label) {
    let valid = if state.tool_inputs.is_empty() {
        matches!(snapshot.object(&label), Some(GeometricObject::Point(_)))
    } else {
        matches!(snapshot.object(&label), Some(GeometricObject::Conic(_)))
    };
    if !valid {
        state.message = format!(
            "{label} is not a {}",
            if state.tool_inputs.is_empty() {
                "point"
            } else {
                "conic"
            },
        );
        return;
    }
    if state.tool_inputs.contains(&label) {
        state.tool_inputs.clear();
        "tangent selection cleared".clone_into(&mut state.message);
        return;
    }
    state.tool_inputs.push(label);
    if state.tool_inputs.len() < 2 {
        "select the conic".clone_into(&mut state.message);
        return;
    }
    let point = state.tool_inputs.remove(0);
    let conic = state.tool_inputs.remove(0);
    create_all_tangents(state, &point, &conic);
}

/// The intersection tool fed from the algebra panel.
fn apply_intersection_label(state: &mut GuiState, snapshot: &GeometrySnapshot, label: Label) {
    if !is_intersectable(snapshot, &label) {
        state.message = format!("{label} is not an intersectable object");
        return;
    }
    if state.tool_inputs.contains(&label) {
        state.tool_inputs.clear();
        "intersection selection cleared".clone_into(&mut state.message);
        return;
    }
    state.tool_inputs.push(label);
    if state.tool_inputs.len() < 2 {
        "select a second object".clone_into(&mut state.message);
        return;
    }
    let first = state.tool_inputs[0].clone();
    let second = state.tool_inputs[1].clone();
    state.tool_inputs.clear();
    create_all_intersections(state, first, second);
}

/// The midpoint tool fed from the algebra panel: a conic means its center.
fn apply_midpoint_label(
    state: &mut GuiState,
    snapshot: &GeometrySnapshot,
    label: Label,
    alt: bool,
) {
    if matches!(snapshot.object(&label), Some(GeometricObject::Conic(_))) {
        create_conic_center(state, label);
    } else if accepts_parameter(state, snapshot, &label, NextParameter::Point, alt) {
        state.tool_inputs.push(label);
        "select a second point".clone_into(&mut state.message);
    }
}

/// Collects one filled-polygon vertex from the algebra panel.
fn apply_filled_polygon_label(
    state: &mut GuiState,
    snapshot: &GeometrySnapshot,
    label: Label,
    alt: bool,
) {
    if accepts_parameter(state, snapshot, &label, NextParameter::RealAffinePoint, alt)
        && !state.tool_inputs.contains(&label)
    {
        state.tool_inputs.push(label);
        "select another vertex; close at the first vertex".clone_into(&mut state.message);
    }
}

/// Feeds one algebra-panel object to the remaining tools.
fn apply_generic_label(state: &mut GuiState, snapshot: &GeometrySnapshot, label: Label, alt: bool) {
    if state.active_tool == ActiveTool::EtcCenter && state.etc_browser.open {
        return;
    }
    if !accepts_parameter(state, snapshot, &label, next_parameter(state), alt) {
        return;
    }
    collect_tool_input(state, label, Vec2::ZERO);
}
