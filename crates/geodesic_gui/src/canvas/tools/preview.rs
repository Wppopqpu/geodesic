use crate::geodesic_core::{
    GeometricObject, LocusParameter, ProjectiveLine, ProjectivePoint, RealAffinePoint,
    Renderability, line_through, perpendicular_foot,
};
use bevy::prelude::*;

use crate::state::{ActiveTool, CanvasScene};

use super::super::selection::{canvas_candidates, select_canvas_point};
use super::intersection::{
    best_intersection_pair, closest_intersection_point, existing_intersection,
    existing_tangent_point, is_intersectable, is_remaining_candidate, matching_tangency_mark,
};
use super::locus::{locus_parameter, select_canvas_point_path, select_canvas_supporting_locus};
use super::tangent::{
    canonical_common_tangent_slots, canonical_tangent_slots, point_has_conic_incidence_mark,
    tangent_input_allowed,
};

/// Points the active cursor tool would define at a world position.
///
/// Only tools that pick a point directly from the cursor preview a point.
pub(in crate::canvas) fn tool_point_preview(
    state: &CanvasScene<'_>,
    world: Vec2,
    camera_scale: f32,
) -> Vec<ProjectivePoint> {
    match state.active_tool {
        ActiveTool::Point => point_tool_preview(state, world, camera_scale),
        ActiveTool::PointOnLocus => point_on_locus_preview(state, world, camera_scale),
        ActiveTool::Intersection => intersection_tool_preview(state, world, camera_scale),
        ActiveTool::Tangent => tangent_tool_preview(state, world, camera_scale),
        ActiveTool::PerpendicularFoot => perpendicular_foot_preview(state, world, camera_scale),
        _ => Vec::new(),
    }
}

fn tangent_tool_preview(
    state: &CanvasScene<'_>,
    world: Vec2,
    camera_scale: f32,
) -> Vec<ProjectivePoint> {
    let Ok(snapshot) = state.project.construction.evaluate() else {
        return Vec::new();
    };
    let Some((first, second)) = tangent_preview_pair(state, &snapshot, world, camera_scale) else {
        return Vec::new();
    };
    match (snapshot.object(&first), snapshot.object(&second)) {
        (Some(GeometricObject::Point(_point)), Some(GeometricObject::Conic(conic))) => {
            point_tangent_preview(state, &snapshot, &first, &second, &conic)
        }
        (Some(GeometricObject::Conic(conic)), Some(GeometricObject::Point(_point))) => {
            point_tangent_preview(state, &snapshot, &second, &first, &conic)
        }
        (Some(GeometricObject::Conic(_)), Some(GeometricObject::Conic(_))) => {
            common_tangent_preview(state, &snapshot, &first, &second)
        }
        _ => Vec::new(),
    }
}

fn tangent_preview_pair(
    state: &CanvasScene<'_>,
    snapshot: &crate::geodesic_core::GeometrySnapshot,
    world: Vec2,
    camera_scale: f32,
) -> Option<(crate::geodesic_core::Label, crate::geodesic_core::Label)> {
    let candidates = canvas_candidates(&state.project, world, camera_scale, state.selection_radius);
    if let Some(first) = state.tool_inputs.first() {
        return candidates
            .into_iter()
            .filter(|label| label != first)
            .find(|label| tangent_input_allowed(snapshot, Some(first), label))
            .map(|second| (first.clone(), second));
    }
    let point = candidates
        .iter()
        .find(|label| matches!(snapshot.object(label), Some(GeometricObject::Point(_))))?;
    let conic = candidates
        .iter()
        .find(|label| matches!(snapshot.object(label), Some(GeometricObject::Conic(_))))?;
    (!point_has_conic_incidence_mark(&state.project, snapshot, point))
        .then(|| (point.clone(), conic.clone()))
}

fn common_tangent_preview(
    state: &CanvasScene<'_>,
    snapshot: &crate::geodesic_core::GeometrySnapshot,
    first: &crate::geodesic_core::Label,
    second: &crate::geodesic_core::Label,
) -> Vec<ProjectivePoint> {
    let Some(GeometricObject::Conic(first_conic)) = snapshot.object(first) else {
        return Vec::new();
    };
    let Ok(slots) = canonical_common_tangent_slots(snapshot, first, second) else {
        return Vec::new();
    };
    slots
        .into_iter()
        .filter_map(|(index, line)| {
            let exists = state
                .project
                .construction
                .definitions()
                .any(|(_, definition)| {
                    common_tangent_definition_matches(definition, first, second, index)
                });
            (!exists)
                .then(|| first_conic.tangent_point(line).ok())
                .flatten()
        })
        .collect()
}

fn common_tangent_definition_matches(
    definition: &crate::geodesic_core::ObjectDefinition,
    first: &crate::geodesic_core::Label,
    second: &crate::geodesic_core::Label,
    index: u32,
) -> bool {
    matches!(
        definition,
        crate::geodesic_core::ObjectDefinition::CommonTangent {
            first: saved_first,
            second: saved_second,
            index: saved_index,
        } if *saved_index == index
            && same_common_tangent_pair(saved_first, saved_second, first, second),
    )
}

fn same_common_tangent_pair(
    saved_first: &crate::geodesic_core::Label,
    saved_second: &crate::geodesic_core::Label,
    first: &crate::geodesic_core::Label,
    second: &crate::geodesic_core::Label,
) -> bool {
    (saved_first == first && saved_second == second)
        || (saved_first == second && saved_second == first)
}

fn point_tangent_preview(
    state: &CanvasScene<'_>,
    snapshot: &crate::geodesic_core::GeometrySnapshot,
    point_label: &crate::geodesic_core::Label,
    conic_label: &crate::geodesic_core::Label,
    conic: &crate::geodesic_core::ComplexProjectiveConic,
) -> Vec<ProjectivePoint> {
    let marked =
        crate::geodesic_document::marked_tangents(&state.project, point_label, conic_label);
    canonical_tangent_slots(snapshot, point_label, conic_label)
        .unwrap_or_default()
        .into_iter()
        .filter(|(_, line)| {
            marked.iter().all(|label| {
                !snapshot.object(label).is_some_and(|object| {
                    matches!(object, GeometricObject::Line(marked) if marked.is_equivalent_to(*line))
                })
            })
        })
        .filter_map(|(_, line)| conic.tangent_point(line).ok())
        .collect()
}

/// The foot of the perpendicular from the chosen point to the hovered track.
fn perpendicular_foot_preview(
    state: &CanvasScene<'_>,
    world: Vec2,
    camera_scale: f32,
) -> Vec<ProjectivePoint> {
    let Some(point_label) = state.tool_inputs.first() else {
        return Vec::new();
    };
    let Some(line_label) =
        select_canvas_supporting_locus(&state.project, world, camera_scale, state.selection_radius)
    else {
        return Vec::new();
    };
    let Ok(snapshot) = state.project.construction.evaluate() else {
        return Vec::new();
    };
    let Some(point) = snapshot
        .object(point_label)
        .and_then(|object| object.point_value())
    else {
        return Vec::new();
    };
    let Some(line) = snapshot
        .object(&line_label)
        .and_then(|object| supporting_line(&object))
    else {
        return Vec::new();
    };
    perpendicular_foot(point, line).ok().into_iter().collect()
}

/// The supporting line of a straight evaluated object.
fn supporting_line(object: &GeometricObject) -> Option<ProjectiveLine> {
    match object {
        GeometricObject::Line(line) => Some(*line),
        GeometricObject::Segment(segment) => {
            line_through(segment.start.projective(), segment.end.projective()).ok()
        }
        GeometricObject::Ray(ray) => {
            line_through(ray.origin.projective(), ray.through.projective()).ok()
        }
        _ => None,
    }
}

fn point_tool_preview(
    state: &CanvasScene<'_>,
    world: Vec2,
    camera_scale: f32,
) -> Vec<ProjectivePoint> {
    if select_canvas_point(&state.project, world, camera_scale, state.selection_radius).is_some() {
        return Vec::new();
    }
    let Ok(snapshot) = state.project.construction.evaluate() else {
        return Vec::new();
    };
    let candidates: Vec<_> =
        canvas_candidates(&state.project, world, camera_scale, state.selection_radius)
            .into_iter()
            .filter(|label| is_intersectable(&snapshot, label))
            .collect();
    if let Some((first, second)) = best_intersection_pair(&snapshot, &candidates) {
        if let Some((tangent, conic)) = matching_tangency_mark(&state.project, &first, &second)
            && existing_tangent_point(&state.project, &tangent, &conic).is_some()
        {
            return Vec::new();
        }
        let Some(point) = closest_intersection_point(&state.project, &first, &second, world) else {
            return Vec::new();
        };
        if existing_intersection(&state.project, &first, &second, point).is_some()
            || !is_remaining_candidate(&state.project, &first, &second, point)
        {
            return Vec::new();
        }
        return vec![point];
    }
    let Some(locus) =
        select_canvas_point_path(&state.project, world, camera_scale, state.selection_radius)
    else {
        return Vec::new();
    };
    let Some(parameter) = locus_parameter(&state.project.construction, &locus, world) else {
        return Vec::new();
    };
    snapshot
        .object(&locus)
        .and_then(|object| locus_point(&object, parameter))
        .into_iter()
        .collect()
}

fn point_on_locus_preview(
    state: &CanvasScene<'_>,
    world: Vec2,
    camera_scale: f32,
) -> Vec<ProjectivePoint> {
    let Some(locus) =
        select_canvas_point_path(&state.project, world, camera_scale, state.selection_radius)
    else {
        return Vec::new();
    };
    let Some(parameter) = locus_parameter(&state.project.construction, &locus, world) else {
        return Vec::new();
    };
    state
        .project
        .construction
        .evaluate()
        .ok()
        .and_then(|snapshot| snapshot.object(&locus))
        .and_then(|object| locus_point(&object, parameter))
        .into_iter()
        .collect()
}

fn intersection_tool_preview(
    state: &CanvasScene<'_>,
    world: Vec2,
    camera_scale: f32,
) -> Vec<ProjectivePoint> {
    let Ok(snapshot) = state.project.construction.evaluate() else {
        return Vec::new();
    };
    let Some(first) = state.tool_inputs.first() else {
        let candidates: Vec<_> =
            canvas_candidates(&state.project, world, camera_scale, state.selection_radius)
                .into_iter()
                .filter(|label| is_intersectable(&snapshot, label))
                .collect();
        let Some((first, second)) = best_intersection_pair(&snapshot, &candidates) else {
            return Vec::new();
        };
        let Some(point) = closest_intersection_point(&state.project, &first, &second, world) else {
            return Vec::new();
        };
        if existing_intersection(&state.project, &first, &second, point).is_some()
            || !is_remaining_candidate(&state.project, &first, &second, point)
        {
            return Vec::new();
        }
        return vec![point];
    };
    let Some(second) =
        canvas_candidates(&state.project, world, camera_scale, state.selection_radius)
            .into_iter()
            .filter(|label| label != first)
            .find(|label| is_intersectable(&snapshot, label))
    else {
        return Vec::new();
    };
    let excluded = crate::geodesic_document::marked_intersections(&state.project, first, &second);
    let remaining = state
        .project
        .construction
        .remaining_intersection_candidates(first, &second, &excluded)
        .unwrap_or_default();
    remaining.into_iter().map(|(_, point)| point).collect()
}

/// Evaluates a locus parameter on an evaluated supporting object.
fn locus_point(object: &GeometricObject, parameter: f64) -> Option<ProjectivePoint> {
    match object {
        GeometricObject::Line(line) => {
            let Renderability::Renderable(line) = line.renderability() else {
                return None;
            };
            Some(ProjectivePoint::real_affine(
                -line.a * line.c + parameter * line.b,
                -line.b * line.c - parameter * line.a,
            ))
        }
        GeometricObject::Segment(segment) => Some(
            RealAffinePoint {
                x: segment.start.x + parameter * (segment.end.x - segment.start.x),
                y: segment.start.y + parameter * (segment.end.y - segment.start.y),
            }
            .projective(),
        ),
        GeometricObject::Ray(ray) => Some(
            RealAffinePoint {
                x: ray.origin.x + parameter * (ray.through.x - ray.origin.x),
                y: ray.origin.y + parameter * (ray.through.y - ray.origin.y),
            }
            .projective(),
        ),
        GeometricObject::Conic(conic) => conic
            .point_at_locus_parameter(LocusParameter::real(parameter))
            .ok(),
        _ => None,
    }
}
