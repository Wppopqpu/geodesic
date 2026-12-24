use crate::geodesic_core::{
    GeoCommand, GeometricObject, GeometrySnapshot, Label, ObjectDefinition, ProjectivePoint,
    RealAffinePoint, Renderability,
};
use bevy::prelude::*;

use crate::state::{ActiveTool, GuiState};

use super::super::selection::{canvas_candidates, select_canvas_point};
use super::naming::{next_tool_label, next_tool_labels};

/// Handles one click of the intersection tool.
///
/// A click that hits two loci at once defines only the intersection closest to
/// the cursor, matching a click on an existing crossing. Clicks on two loci in
/// turn define every branch.
pub(super) fn apply_intersection_click(state: &mut GuiState, world: Vec2, camera_scale: f32) {
    let Ok(snapshot) = state.project.construction.evaluate() else {
        "error: unable to evaluate the construction".clone_into(&mut state.message);
        return;
    };
    let candidates: Vec<_> =
        canvas_candidates(&state.project, world, camera_scale, state.selection_radius)
            .into_iter()
            .filter(|label| is_intersectable(&snapshot, label))
            .collect();
    let Some(input) = candidates.first().cloned() else {
        "select a line, segment, ray, or circle".clone_into(&mut state.message);
        return;
    };
    if state.tool_inputs.is_empty()
        && let Some((first, second)) = best_intersection_pair(&snapshot, &candidates)
    {
        create_closest_intersection(state, first, second, world);
        return;
    }
    if state.tool_inputs.contains(&input) {
        state.tool_inputs.clear();
        "intersection selection cleared".clone_into(&mut state.message);
        return;
    }
    state.tool_inputs.push(input);
    if state.tool_inputs.len() < 2 {
        "select a second object".clone_into(&mut state.message);
        return;
    }
    let first = state.tool_inputs[0].clone();
    let second = state.tool_inputs[1].clone();
    state.tool_inputs.clear();
    create_all_intersections(state, first, second);
}

pub(super) fn is_intersectable(snapshot: &GeometrySnapshot, label: &Label) -> bool {
    matches!(
        snapshot.object(label),
        Some(
            GeometricObject::Line(_)
                | GeometricObject::Segment(_)
                | GeometricObject::Ray(_)
                | GeometricObject::Conic(_)
        ),
    )
}

/// Picks the pair to intersect when a click hits at least two objects.
pub(super) fn best_intersection_pair(
    snapshot: &GeometrySnapshot,
    candidates: &[Label],
) -> Option<(Label, Label)> {
    (candidates.len() >= 2)
        .then(|| best_pair(snapshot, candidates))
        .flatten()
}

/// Prefers a straight locus paired with a conic when a click hits several
/// objects, otherwise keeps the hit order.
fn best_pair(snapshot: &GeometrySnapshot, candidates: &[Label]) -> Option<(Label, Label)> {
    let is_conic =
        |label: &Label| matches!(snapshot.object(label), Some(GeometricObject::Conic(_)));
    let conic = candidates.iter().find(|label| is_conic(label));
    let straight = candidates.iter().find(|label| !is_conic(label));
    if let (Some(conic), Some(straight)) = (conic, straight) {
        return Some((straight.clone(), conic.clone()));
    }
    let mut remaining = candidates.iter();
    Some((remaining.next()?.clone(), remaining.next()?.clone()))
}

/// Point input for a tool.
///
/// With Alt a directed straight object stands for its point at infinity.
pub(super) fn select_point_input(
    state: &GuiState,
    world: Vec2,
    camera_scale: f32,
    alt: bool,
) -> Option<Label> {
    select_canvas_point(&state.project, world, camera_scale, state.selection_radius).or_else(|| {
        if !alt {
            return None;
        }
        let snapshot = state.project.construction.evaluate().ok()?;
        canvas_candidates(&state.project, world, camera_scale, state.selection_radius)
            .into_iter()
            .find(|label| {
                snapshot
                    .object(label)
                    .map(|object| object.point_value())
                    .is_some()
            })
    })
}

/// A conic under the cursor, used by the midpoint/center tool.
pub(super) fn select_canvas_conic(
    state: &GuiState,
    world: Vec2,
    camera_scale: f32,
) -> Option<Label> {
    let snapshot = state.project.construction.evaluate().ok()?;
    canvas_candidates(&state.project, world, camera_scale, state.selection_radius)
        .into_iter()
        .find(|label| matches!(snapshot.object(label), Some(GeometricObject::Conic(_))))
}

/// The intersection branch nearest the cursor for a pair of loci.
pub(super) fn closest_intersection_point(
    project: &crate::geodesic_document::Project,
    first: &Label,
    second: &Label,
    world: Vec2,
) -> Option<ProjectivePoint> {
    let branch = closest_branch(project, first, second, world);
    project
        .construction
        .intersection_candidates(first, second)
        .ok()?
        .into_iter()
        .find(|(candidate, _)| *candidate == branch)
        .map(|(_, point)| point)
}

/// Whether a crossing remains available after the current marks are excluded.
pub(super) fn is_remaining_candidate(
    project: &crate::geodesic_document::Project,
    first: &Label,
    second: &Label,
    point: ProjectivePoint,
) -> bool {
    let excluded = crate::geodesic_document::marked_intersections(project, first, second);
    excluded.is_empty()
        || project
            .construction
            .remaining_intersection_candidates(first, second, &excluded)
            .is_ok_and(|points| {
                points
                    .iter()
                    .any(|(_, candidate)| candidate.is_equivalent_to(point))
            })
}

pub(super) fn create_closest_intersection(
    state: &mut GuiState,
    first: Label,
    second: Label,
    world: Vec2,
) {
    let Some(point) = closest_intersection_point(&state.project, &first, &second, world) else {
        "error: intersection is not defined here".clone_into(&mut state.message);
        return;
    };
    if let Some(existing) = existing_intersection(&state.project, &first, &second, point) {
        state.select_only(existing.clone());
        state.message = format!("selected intersection {existing}");
        return;
    }
    let excluded = crate::geodesic_document::marked_intersections(&state.project, &first, &second);
    if excluded.is_empty() {
        create_ordinary_at(state, first, second, point);
    } else {
        create_remaining_at(state, first, second, point, excluded);
    }
}

fn create_ordinary_at(state: &mut GuiState, first: Label, second: Label, point: ProjectivePoint) {
    let Some(branch) = state
        .project
        .construction
        .intersection_candidates(&first, &second)
        .ok()
        .and_then(|candidates| {
            candidates
                .into_iter()
                .find(|(_, candidate)| candidate.is_equivalent_to(point))
        })
        .map(|(branch, _)| branch)
    else {
        "error: intersection has no branch".clone_into(&mut state.message);
        return;
    };
    let Some(label) = next_tool_label(&state.project.construction, ActiveTool::Intersection) else {
        "error: unable to create an object label".clone_into(&mut state.message);
        return;
    };
    let command = GeoCommand::AddIntersection {
        label: label.clone(),
        first,
        second,
        branch,
    };
    apply_single_intersection(state, &label, command);
}

fn create_remaining_at(
    state: &mut GuiState,
    first: Label,
    second: Label,
    point: ProjectivePoint,
    excluded: Vec<Label>,
) {
    let remaining = state
        .project
        .construction
        .remaining_intersection_candidates(&first, &second, &excluded)
        .unwrap_or_default();
    let Some(index) = remaining
        .iter()
        .position(|(_, candidate)| candidate.is_equivalent_to(point))
    else {
        "error: intersection has no remaining branch".clone_into(&mut state.message);
        return;
    };
    let Some(label) = next_tool_label(&state.project.construction, ActiveTool::Intersection) else {
        "error: unable to create an object label".clone_into(&mut state.message);
        return;
    };
    let command = GeoCommand::AddRemainingIntersection {
        label: label.clone(),
        first,
        second,
        excluded,
        index: u32::try_from(index + 1).unwrap_or(u32::MAX),
    };
    apply_single_intersection(state, &label, command);
}

fn apply_single_intersection(state: &mut GuiState, label: &Label, command: GeoCommand) {
    match state.project.construction.apply(command) {
        Ok(()) => {
            state.select_only(label.clone());
            state.message = format!("created intersection {label}");
            state.sync_lisp_draft();
        }
        Err(error) => state.message = format!("error: {error}"),
    }
}

/// Finds an existing intersection object of a pair at a given point.
pub(super) fn existing_intersection(
    project: &crate::geodesic_document::Project,
    first: &Label,
    second: &Label,
    point: ProjectivePoint,
) -> Option<Label> {
    let snapshot = project.construction.evaluate().ok()?;
    project
        .construction
        .definitions()
        .find_map(|(label, definition)| {
            let matches_pair = match definition {
                ObjectDefinition::Intersection {
                    first: left,
                    second: right,
                    ..
                }
                | ObjectDefinition::RemainingIntersection {
                    first: left,
                    second: right,
                    ..
                } => (left == first && right == second) || (left == second && right == first),
                _ => false,
            };
            if !matches_pair {
                return None;
            }
            match snapshot.object(label) {
                Some(GeometricObject::Point(existing)) if existing.is_equivalent_to(point) => {
                    Some(label.clone())
                }
                _ => None,
            }
        })
}

fn closest_branch(
    project: &crate::geodesic_document::Project,
    first: &Label,
    second: &Label,
    world: Vec2,
) -> u32 {
    let cursor = RealAffinePoint {
        x: f64::from(world.x),
        y: f64::from(world.y),
    };
    project
        .construction
        .intersection_candidates(first, second)
        .unwrap_or_default()
        .into_iter()
        .min_by(|(_, left), (_, right)| {
            distance_to_cursor(*left, cursor).total_cmp(&distance_to_cursor(*right, cursor))
        })
        .map_or(1, |(branch, _)| branch)
}

fn distance_to_cursor(point: ProjectivePoint, cursor: RealAffinePoint) -> f64 {
    match point.renderability() {
        Renderability::Renderable(point) => point.distance_to(cursor),
        _ => f64::INFINITY,
    }
}

pub(super) fn create_all_intersections(state: &mut GuiState, first: Label, second: Label) {
    let excluded = crate::geodesic_document::marked_intersections(&state.project, &first, &second);
    if excluded.is_empty() {
        create_all_intersections_exact(state, &first, &second);
        return;
    }
    let remaining = match state
        .project
        .construction
        .remaining_intersection_candidates(&first, &second, &excluded)
    {
        Ok(remaining) => remaining,
        Err(error) => {
            state.message = format!("error: {error}");
            return;
        }
    };
    if remaining.is_empty() {
        "all intersections already exist".clone_into(&mut state.message);
        return;
    }
    let count = u32::try_from(remaining.len()).unwrap_or(u32::MAX);
    let Some(labels) =
        next_tool_labels(&state.project.construction, ActiveTool::Intersection, count)
    else {
        "error: unable to create object labels".clone_into(&mut state.message);
        return;
    };
    match state
        .project
        .construction
        .apply(GeoCommand::AddRemainingIntersections {
            labels: labels.clone(),
            first,
            second,
            excluded,
        }) {
        Ok(()) => finish_created_intersections(state, &labels),
        Err(error) => state.message = format!("error: {error}"),
    }
}

fn create_all_intersections_exact(state: &mut GuiState, first: &Label, second: &Label) {
    let candidates = match state
        .project
        .construction
        .intersection_candidates(first, second)
    {
        Ok(candidates) => candidates,
        Err(error) => {
            state.message = format!("error: {error}");
            return;
        }
    };
    if candidates.is_empty() {
        "no intersection exists".clone_into(&mut state.message);
        return;
    }
    let Some(labels) = next_tool_labels(
        &state.project.construction,
        ActiveTool::Intersection,
        u32::try_from(candidates.len()).unwrap_or(u32::MAX),
    ) else {
        "error: unable to create object labels".clone_into(&mut state.message);
        return;
    };
    match state
        .project
        .construction
        .apply_batch(
            labels
                .iter()
                .cloned()
                .zip(candidates)
                .map(|(label, (branch, _))| GeoCommand::AddIntersection {
                    label,
                    first: first.clone(),
                    second: second.clone(),
                    branch,
                }),
        ) {
        Ok(()) => finish_created_intersections(state, &labels),
        Err(error) => state.message = format!("error: {error}"),
    }
}

fn finish_created_intersections(state: &mut GuiState, labels: &[Label]) {
    state.select_many(labels.iter().cloned());
    state.message = format!(
        "created intersections {}",
        labels
            .iter()
            .map(ToString::to_string)
            .collect::<Vec<_>>()
            .join(" "),
    );
    state.sync_lisp_draft();
}
