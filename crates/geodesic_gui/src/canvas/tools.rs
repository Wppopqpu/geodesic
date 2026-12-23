use bevy::prelude::*;
use geodesic_core::{
    Construction, GeoCommand, GeometricObject, GeometrySnapshot, Label, LocusParameter,
    ObjectDefinition, ProjectivePoint, RealAffinePoint, Renderability, TransformDefinition,
};

use crate::state::{ActiveTool, GuiState, SimilaritySourceChoice};

use super::selection::{canvas_candidates, select_canvas_object, select_canvas_point};

/// What the next canvas input of a tool must be.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum NextParameter {
    /// A point; with Alt a directed straight object stands for its point at
    /// infinity.
    Point,
    /// A point that the construction later requires to be real affine.
    RealAffinePoint,
    /// A line, segment, or ray.
    SupportingLocus,
    /// A line, segment, ray, or conic.
    Locus,
    /// A point or a conic.
    PointOrConic,
    /// A filled polygon.
    FilledPolygon,
    /// An object the transform tools can map.
    Transformable,
    /// Any object.
    Any,
}

/// How many canvas inputs the active tool needs before it commits.
fn required_inputs(state: &GuiState) -> usize {
    match state.active_tool {
        ActiveTool::Rotate => match state.similarity_source {
            SimilaritySourceChoice::CenterPair => 4,
            SimilaritySourceChoice::TwoPairs => 5,
        },
        tool => tool.input_count(),
    }
}

/// The next parameter the active tool expects.
fn next_parameter(state: &GuiState) -> NextParameter {
    match state.active_tool {
        ActiveTool::Move | ActiveTool::Mark | ActiveTool::Visibility => NextParameter::Any,
        ActiveTool::Point | ActiveTool::PointOnLocus | ActiveTool::Intersection => {
            NextParameter::Locus
        }
        ActiveTool::PolygonArea => NextParameter::FilledPolygon,
        tool if tool.is_transform() && state.tool_inputs.is_empty() => NextParameter::Transformable,
        ActiveTool::ReflectLine => NextParameter::SupportingLocus,
        ActiveTool::Midpoint if state.tool_inputs.is_empty() => NextParameter::PointOrConic,
        ActiveTool::Parallel | ActiveTool::Perpendicular | ActiveTool::Parabola
            if !state.tool_inputs.is_empty() =>
        {
            NextParameter::SupportingLocus
        }
        ActiveTool::Segment
        | ActiveTool::Ray
        | ActiveTool::Vector
        | ActiveTool::CircularArc
        | ActiveTool::CircularSector
        | ActiveTool::Semicircle
        | ActiveTool::FilledPolygon
        | ActiveTool::RegularPolygon
        | ActiveTool::AngleBisector
        | ActiveTool::PerpendicularBisector
        | ActiveTool::ReflectPoint
        | ActiveTool::Translate
        | ActiveTool::Rotate
        | ActiveTool::Dilate => NextParameter::RealAffinePoint,
        ActiveTool::Line
        | ActiveTool::CircleCenterPoint
        | ActiveTool::CircleThreePoints
        | ActiveTool::Ellipse
        | ActiveTool::Hyperbola
        | ActiveTool::ConicFivePoints
        | ActiveTool::Parallel
        | ActiveTool::Perpendicular
        | ActiveTool::Parabola
        | ActiveTool::Midpoint => NextParameter::Point,
    }
}

fn accepts_parameter(
    state: &GuiState,
    snapshot: &GeometrySnapshot,
    label: &Label,
    parameter: NextParameter,
    alt: bool,
) -> bool {
    let object = snapshot.object(label);
    let object = object.as_ref();
    match parameter {
        NextParameter::Point => match object {
            Some(GeometricObject::Point(_)) => true,
            Some(object) if alt => object.point_value().is_some(),
            _ => false,
        },
        NextParameter::RealAffinePoint => matches!(object, Some(GeometricObject::Point(_))),
        NextParameter::SupportingLocus => matches!(
            object,
            Some(GeometricObject::Line(_) | GeometricObject::Segment(_) | GeometricObject::Ray(_)),
        ),
        NextParameter::Locus => matches!(
            object,
            Some(
                GeometricObject::Line(_)
                    | GeometricObject::Segment(_)
                    | GeometricObject::Ray(_)
                    | GeometricObject::Conic(_)
            ),
        ),
        NextParameter::PointOrConic => {
            matches!(
                object,
                Some(GeometricObject::Point(_) | GeometricObject::Conic(_)),
            ) || (alt && object.map(GeometricObject::point_value).is_some())
        }
        NextParameter::FilledPolygon => is_area_target(state, label),
        NextParameter::Transformable => object.is_some_and(is_transformable_object),
        NextParameter::Any => true,
    }
}

/// Whether an evaluated object has a transformed representation.
fn is_transformable_object(object: &GeometricObject) -> bool {
    matches!(
        object,
        GeometricObject::Point(_)
            | GeometricObject::Line(_)
            | GeometricObject::Segment(_)
            | GeometricObject::Ray(_)
            | GeometricObject::Vector(_)
            | GeometricObject::Conic(_)
            | GeometricObject::FilledPolygon(_),
    )
}

/// The nearest object the transform tools can map.
fn select_transformable_object(state: &GuiState, world: Vec2, camera_scale: f32) -> Option<Label> {
    let snapshot = state.project.construction.evaluate().ok()?;
    canvas_candidates(&state.project, world, camera_scale)
        .into_iter()
        .find(|label| {
            snapshot
                .object(label)
                .is_some_and(|object| is_transformable_object(&object))
        })
}

pub(super) fn tool_hover_target(
    state: &GuiState,
    world: Vec2,
    camera_scale: f32,
    alt: bool,
) -> Vec<geodesic_core::Label> {
    if state.regular_polygon_input.is_some() {
        return Vec::new();
    }
    let parameter = next_parameter(state);
    let Ok(snapshot) = state.project.construction.evaluate() else {
        return Vec::new();
    };
    let candidates = canvas_candidates(&state.project, world, camera_scale);
    if state.tool_inputs.is_empty()
        && matches!(
            state.active_tool,
            ActiveTool::Point | ActiveTool::Intersection,
        )
    {
        let intersectable: Vec<_> = candidates
            .iter()
            .filter(|label| is_intersectable(&snapshot, label))
            .cloned()
            .collect();
        if let Some((first, second)) = best_intersection_pair(&snapshot, &intersectable) {
            return vec![first, second];
        }
    }
    candidates
        .into_iter()
        .find(|label| accepts_parameter(state, &snapshot, label, parameter, alt))
        .into_iter()
        .collect()
}

/// Whether a label names a filled polygon the area tool can measure.
pub(super) fn is_area_target(state: &GuiState, label: &geodesic_core::Label) -> bool {
    state
        .project
        .construction
        .definitions()
        .any(|(candidate, definition)| {
            candidate == label
                && matches!(
                    definition,
                    ObjectDefinition::FilledPolygon { .. }
                        | ObjectDefinition::RegularPolygon { .. },
                )
        })
}

pub(super) fn apply_tool_click(state: &mut GuiState, world: Vec2, camera_scale: f32, alt: bool) {
    if state.regular_polygon_input.is_some() {
        return;
    }
    if state.active_tool == ActiveTool::PolygonArea {
        apply_polygon_area_click(state, world, camera_scale);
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
    if state.active_tool == ActiveTool::Midpoint
        && state.tool_inputs.is_empty()
        && select_canvas_point(&state.project, world, camera_scale).is_none()
        && let Some(conic) = select_canvas_conic(state, world, camera_scale)
    {
        create_conic_center(state, conic);
        return;
    }
    let parameter = next_parameter(state);
    let Some(input) = select_tool_input(state, world, camera_scale, alt, parameter) else {
        state.message = state.tool_hint().to_owned();
        return;
    };
    if state.active_tool == ActiveTool::FilledPolygon {
        apply_filled_polygon_input(state, input);
        return;
    }
    state.tool_inputs.push(input);
    finish_collected_inputs(state, world);
}

/// The Polygon area tool: measures the filled polygon under the cursor.
fn apply_polygon_area_click(state: &mut GuiState, world: Vec2, camera_scale: f32) {
    let Some(polygon) = canvas_candidates(&state.project, world, camera_scale)
        .into_iter()
        .find(|label| is_area_target(state, label))
    else {
        "select a filled polygon".clone_into(&mut state.message);
        return;
    };
    create_polygon_area(state, polygon);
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
        select_canvas_point_path(&state.project, world, camera_scale)
    } else if parameter == NextParameter::SupportingLocus {
        select_canvas_supporting_locus(&state.project, world, camera_scale)
    } else if parameter == NextParameter::Transformable {
        select_transformable_object(state, world, camera_scale)
    } else {
        select_point_input(state, world, camera_scale, alt)
    }
}

/// Collects one vertex of a filled polygon, closing it at the first vertex.
fn apply_filled_polygon_input(state: &mut GuiState, input: Label) {
    if state.tool_inputs.first() == Some(&input) && state.tool_inputs.len() >= 3 {
        let vertices = std::mem::take(&mut state.tool_inputs);
        let Some(label) = next_tool_label(&state.project.construction, state.active_tool) else {
            "error: unable to create an object label".clone_into(&mut state.message);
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
                state.message = format!("created polygon {label}");
                state.sync_lisp_draft();
            }
            Err(error) => state.message = format!("error: {error}"),
        }
    } else if state.tool_inputs.contains(&input) {
        "select a new vertex or close at the first vertex".clone_into(&mut state.message);
    } else {
        state.tool_inputs.push(input);
        "select another vertex; close at the first vertex".clone_into(&mut state.message);
    }
}

/// Finishes the construction once its inputs are collected.
fn finish_collected_inputs(state: &mut GuiState, world: Vec2) {
    let expected = required_inputs(state);
    if state.tool_inputs.len() < expected {
        state.message = state.tool_hint().to_owned();
        return;
    }
    let inputs = std::mem::take(&mut state.tool_inputs);
    finish_generic_tool(state, &inputs, world);
}

/// The Point tool: free on empty canvas, constrained on a locus, or an
/// intersection at a crossing.
fn apply_point_click(state: &mut GuiState, world: Vec2, camera_scale: f32) {
    if let Some(existing) = select_canvas_point(&state.project, world, camera_scale) {
        state.message = format!("point {existing} already exists");
        return;
    }
    let snapshot = state.project.construction.evaluate().ok();
    let candidates: Vec<_> = canvas_candidates(&state.project, world, camera_scale)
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
    if let Some(locus) = select_canvas_point_path(&state.project, world, camera_scale) {
        create_point_on_locus(state, locus, world);
        return;
    }
    let Some(label) = next_tool_label(&state.project.construction, ActiveTool::Point) else {
        "error: unable to create an object label".clone_into(&mut state.message);
        return;
    };
    match state.project.construction.apply(GeoCommand::AddPoint {
        label: label.clone(),
        point: ProjectivePoint::real_affine(f64::from(world.x), f64::from(world.y)),
    }) {
        Ok(()) => {
            state.select_only(label.clone());
            state.message = format!("created point {label}");
            state.sync_lisp_draft();
        }
        Err(error) => state.message = format!("error: {error}"),
    }
}

/// Creates a point constrained to a locus at the clicked parameter.
fn create_point_on_locus(state: &mut GuiState, locus: Label, world: Vec2) {
    let Some(parameter) = locus_parameter(&state.project.construction, &locus, world) else {
        "point on this locus is not supported".clone_into(&mut state.message);
        return;
    };
    let Some(label) = next_tool_label(&state.project.construction, ActiveTool::PointOnLocus) else {
        "error: unable to create an object label".clone_into(&mut state.message);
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
            state.message = format!("created point on object {label}");
            state.sync_lisp_draft();
        }
        Err(error) => state.message = format!("error: {error}"),
    }
}

/// Creates a filled-polygon area measurement.
fn create_polygon_area(state: &mut GuiState, polygon: Label) {
    let Some(label) = next_tool_label(&state.project.construction, ActiveTool::PolygonArea) else {
        "error: unable to create an object label".clone_into(&mut state.message);
        return;
    };
    match state
        .project
        .construction
        .apply(GeoCommand::AddPolygonArea {
            label: label.clone(),
            polygon,
        }) {
        Ok(()) => {
            state.select_only(label.clone());
            state.message = format!("created area {label}");
            state.sync_lisp_draft();
        }
        Err(error) => state.message = format!("error: {error}"),
    }
}

/// Creates the center of a conic.
fn create_conic_center(state: &mut GuiState, conic: Label) {
    let Some(label) = next_prefixed_labels(&state.project.construction, "center", 1)
        .and_then(|labels| labels.first().cloned())
    else {
        "error: unable to create an object label".clone_into(&mut state.message);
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
            state.message = format!("created center {label}");
            state.sync_lisp_draft();
        }
        Err(error) => state.message = format!("error: {error}"),
    }
}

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
    if !accepts_parameter(state, snapshot, &label, next_parameter(state), alt) {
        return;
    }
    state.tool_inputs.push(label);
    finish_collected_inputs(state, Vec2::ZERO);
}

/// Points the active cursor tool would define at a world position.
///
/// Only tools that pick a point directly from the cursor preview a point.
pub(super) fn tool_point_preview(
    state: &GuiState,
    world: Vec2,
    camera_scale: f32,
) -> Vec<ProjectivePoint> {
    match state.active_tool {
        ActiveTool::Point => point_tool_preview(state, world, camera_scale),
        ActiveTool::PointOnLocus => point_on_locus_preview(state, world, camera_scale),
        ActiveTool::Intersection => intersection_tool_preview(state, world, camera_scale),
        _ => Vec::new(),
    }
}

fn point_tool_preview(state: &GuiState, world: Vec2, camera_scale: f32) -> Vec<ProjectivePoint> {
    if select_canvas_point(&state.project, world, camera_scale).is_some() {
        return Vec::new();
    }
    let Ok(snapshot) = state.project.construction.evaluate() else {
        return Vec::new();
    };
    let candidates: Vec<_> = canvas_candidates(&state.project, world, camera_scale)
        .into_iter()
        .filter(|label| is_intersectable(&snapshot, label))
        .collect();
    if let Some((first, second)) = best_intersection_pair(&snapshot, &candidates) {
        let Some(point) = closest_intersection_point(state, &first, &second, world) else {
            return Vec::new();
        };
        if existing_intersection(state, &first, &second, point).is_some() {
            return Vec::new();
        }
        return vec![point];
    }
    let Some(locus) = select_canvas_point_path(&state.project, world, camera_scale) else {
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
    state: &GuiState,
    world: Vec2,
    camera_scale: f32,
) -> Vec<ProjectivePoint> {
    let Some(locus) = select_canvas_point_path(&state.project, world, camera_scale) else {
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
    state: &GuiState,
    world: Vec2,
    camera_scale: f32,
) -> Vec<ProjectivePoint> {
    let Ok(snapshot) = state.project.construction.evaluate() else {
        return Vec::new();
    };
    let Some(first) = state.tool_inputs.first() else {
        let candidates: Vec<_> = canvas_candidates(&state.project, world, camera_scale)
            .into_iter()
            .filter(|label| is_intersectable(&snapshot, label))
            .collect();
        let Some((first, second)) = best_intersection_pair(&snapshot, &candidates) else {
            return Vec::new();
        };
        let Some(point) = closest_intersection_point(state, &first, &second, world) else {
            return Vec::new();
        };
        if existing_intersection(state, &first, &second, point).is_some() {
            return Vec::new();
        }
        return vec![point];
    };
    let Some(second) = canvas_candidates(&state.project, world, camera_scale)
        .into_iter()
        .filter(|label| label != first)
        .find(|label| is_intersectable(&snapshot, label))
    else {
        return Vec::new();
    };
    let excluded = geodesic_document::marked_intersections(&state.project, first, &second);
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

/// Handles one click of the intersection tool.
///
/// A click that hits two loci at once defines only the intersection closest to
/// the cursor, matching a click on an existing crossing. Clicks on two loci in
/// turn define every branch.
fn apply_intersection_click(state: &mut GuiState, world: Vec2, camera_scale: f32) {
    let Ok(snapshot) = state.project.construction.evaluate() else {
        "error: unable to evaluate the construction".clone_into(&mut state.message);
        return;
    };
    let candidates: Vec<_> = canvas_candidates(&state.project, world, camera_scale)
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

fn is_intersectable(snapshot: &GeometrySnapshot, label: &Label) -> bool {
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
fn best_intersection_pair(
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
fn select_point_input(
    state: &GuiState,
    world: Vec2,
    camera_scale: f32,
    alt: bool,
) -> Option<Label> {
    select_canvas_point(&state.project, world, camera_scale).or_else(|| {
        if !alt {
            return None;
        }
        let snapshot = state.project.construction.evaluate().ok()?;
        canvas_candidates(&state.project, world, camera_scale)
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
fn select_canvas_conic(state: &GuiState, world: Vec2, camera_scale: f32) -> Option<Label> {
    let snapshot = state.project.construction.evaluate().ok()?;
    canvas_candidates(&state.project, world, camera_scale)
        .into_iter()
        .find(|label| matches!(snapshot.object(label), Some(GeometricObject::Conic(_))))
}

/// The intersection branch nearest the cursor for a pair of loci.
fn closest_intersection_point(
    state: &GuiState,
    first: &Label,
    second: &Label,
    world: Vec2,
) -> Option<ProjectivePoint> {
    let branch = closest_branch(state, first, second, world);
    state
        .project
        .construction
        .intersection_candidates(first, second)
        .ok()?
        .into_iter()
        .find(|(candidate, _)| *candidate == branch)
        .map(|(_, point)| point)
}

fn create_closest_intersection(state: &mut GuiState, first: Label, second: Label, world: Vec2) {
    let Some(point) = closest_intersection_point(state, &first, &second, world) else {
        "error: intersection is not defined here".clone_into(&mut state.message);
        return;
    };
    if let Some(existing) = existing_intersection(state, &first, &second, point) {
        state.select_only(existing.clone());
        state.message = format!("selected intersection {existing}");
        return;
    }
    let excluded = geodesic_document::marked_intersections(&state.project, &first, &second);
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
    match state
        .project
        .construction
        .apply(GeoCommand::AddRemainingIntersection {
            label: label.clone(),
            first,
            second,
            excluded,
            index: u32::try_from(index + 1).unwrap_or(u32::MAX),
        }) {
        Ok(()) => {
            state.select_only(label.clone());
            state.message = format!("created intersection {label}");
            state.sync_lisp_draft();
        }
        Err(error) => state.message = format!("error: {error}"),
    }
}

/// Finds an existing intersection object of a pair at a given point.
fn existing_intersection(
    state: &GuiState,
    first: &Label,
    second: &Label,
    point: ProjectivePoint,
) -> Option<Label> {
    let snapshot = state.project.construction.evaluate().ok()?;
    state
        .project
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

fn closest_branch(state: &GuiState, first: &Label, second: &Label, world: Vec2) -> u32 {
    let cursor = RealAffinePoint {
        x: f64::from(world.x),
        y: f64::from(world.y),
    };
    state
        .project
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

fn create_all_intersections(state: &mut GuiState, first: Label, second: Label) {
    let excluded = geodesic_document::marked_intersections(&state.project, &first, &second);
    if excluded.is_empty() {
        create_all_intersections_exact(state, first, second);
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
        Ok(()) => {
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
        Err(error) => state.message = format!("error: {error}"),
    }
}

fn create_all_intersections_exact(state: &mut GuiState, first: Label, second: Label) {
    let count = match state
        .project
        .construction
        .intersection_candidates(&first, &second)
    {
        Ok(candidates) => u32::try_from(candidates.len()).unwrap_or(u32::MAX),
        Err(error) => {
            state.message = format!("error: {error}");
            return;
        }
    };
    if count == 0 {
        "no intersection exists".clone_into(&mut state.message);
        return;
    }
    let Some(labels) =
        next_tool_labels(&state.project.construction, ActiveTool::Intersection, count)
    else {
        "error: unable to create object labels".clone_into(&mut state.message);
        return;
    };
    match state
        .project
        .construction
        .apply(GeoCommand::AddIntersections {
            labels: labels.clone(),
            first,
            second,
        }) {
        Ok(()) => {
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
        Err(error) => state.message = format!("error: {error}"),
    }
}

pub(super) fn select_canvas_supporting_locus(
    project: &geodesic_document::Project,
    world: Vec2,
    camera_scale: f32,
) -> Option<geodesic_core::Label> {
    let label = select_canvas_object(project, world, camera_scale)?;
    matches!(
        project.construction.evaluate().ok()?.object(&label),
        Some(GeometricObject::Line(_) | GeometricObject::Segment(_) | GeometricObject::Ray(_)),
    )
    .then_some(label)
}

pub(super) fn select_canvas_point_path(
    project: &geodesic_document::Project,
    world: Vec2,
    camera_scale: f32,
) -> Option<geodesic_core::Label> {
    let label = select_canvas_object(project, world, camera_scale)?;
    matches!(
        project.construction.evaluate().ok()?.object(&label),
        Some(
            GeometricObject::Line(_)
                | GeometricObject::Segment(_)
                | GeometricObject::Ray(_)
                | GeometricObject::Conic(_)
        ),
    )
    .then_some(label)
}

pub(super) fn locus_parameter(
    construction: &geodesic_core::Construction,
    label: &geodesic_core::Label,
    world: Vec2,
) -> Option<f64> {
    match construction.evaluate().ok()?.object(label)? {
        GeometricObject::Line(line) => line.affine_parameter(geodesic_core::RealAffinePoint {
            x: f64::from(world.x),
            y: f64::from(world.y),
        }),
        GeometricObject::Segment(segment) => {
            Some(affine_locus_parameter(segment.start, segment.end, world).clamp(0.0, 1.0))
        }
        GeometricObject::Ray(ray) => {
            Some(affine_locus_parameter(ray.origin, ray.through, world).max(0.0))
        }
        GeometricObject::Conic(conic) => {
            if let geodesic_core::ConicRenderability::Renderable(
                geodesic_core::AffineConic::Circle(circle),
            ) = conic.renderability()
            {
                return Some(
                    (f64::from(world.y) - circle.center.y)
                        .atan2(f64::from(world.x) - circle.center.x),
                );
            }
            closest_conic_parameter(conic, world)
        }
        GeometricObject::Point(_)
        | GeometricObject::Vector(_)
        | GeometricObject::CircularArc(_)
        | GeometricObject::CircularSector(_)
        | GeometricObject::FilledPolygon(_)
        | GeometricObject::Measurement(_) => None,
    }
}

pub(super) fn affine_locus_parameter(
    start: geodesic_core::RealAffinePoint,
    end: geodesic_core::RealAffinePoint,
    world: Vec2,
) -> f64 {
    let dx = end.x - start.x;
    let dy = end.y - start.y;
    ((f64::from(world.x) - start.x) * dx + (f64::from(world.y) - start.y) * dy)
        / (dx * dx + dy * dy)
}

/// Number of uniform conic-parameter samples before refinement.
const CONIC_PARAMETER_SAMPLES: u32 = 128;
/// Golden-section iterations that remove the sample discretization.
const CONIC_PARAMETER_REFINEMENTS: usize = 32;
/// Golden-section interior ratio, `1 / phi`.
const GOLDEN_RATIO_COMPLEMENT: f64 = 0.618_033_988_749_894_9;

/// Samples a conic's locus parameter to find the point nearest the cursor.
///
/// The parameter is `tan(angle)` with the angle sampled uniformly in
/// `(-PI/2, PI/2)`; the best sample is then refined by golden-section search so
/// the result is continuous rather than quantized to the sample grid.
fn closest_conic_parameter(
    conic: geodesic_core::ComplexProjectiveConic,
    world: Vec2,
) -> Option<f64> {
    let cursor = geodesic_core::RealAffinePoint {
        x: f64::from(world.x),
        y: f64::from(world.y),
    };
    let parameterization = conic.locus_parameterization().ok()?;
    let (_, best_angle) = nearest_conic_sample(&parameterization, cursor)?;
    let step = std::f64::consts::PI / f64::from(CONIC_PARAMETER_SAMPLES);
    Some(refine_conic_angle(&parameterization, cursor, best_angle, step).tan())
}

/// Distance from the cursor to the conic point at `angle`, if it is renderable.
fn conic_distance_at(
    parameterization: &geodesic_core::LocusParameterization,
    cursor: geodesic_core::RealAffinePoint,
    angle: f64,
) -> Option<f64> {
    let parameter = angle.tan();
    if !parameter.is_finite() {
        return None;
    }
    let point = parameterization
        .point(geodesic_core::LocusParameter::real(parameter).value())
        .ok()?;
    let geodesic_core::Renderability::Renderable(point) = point.renderability() else {
        return None;
    };
    Some(point.distance_to(cursor))
}

/// The sampled angle whose conic point is nearest the cursor, with its distance.
fn nearest_conic_sample(
    parameterization: &geodesic_core::LocusParameterization,
    cursor: geodesic_core::RealAffinePoint,
) -> Option<(f64, f64)> {
    let mut best: Option<(f64, f64)> = None;
    for index in 0..=CONIC_PARAMETER_SAMPLES {
        let angle =
            std::f64::consts::PI * (f64::from(index) / f64::from(CONIC_PARAMETER_SAMPLES) - 0.5);
        if let Some(distance) = conic_distance_at(parameterization, cursor, angle)
            && best.is_none_or(|(best_distance, _)| distance < best_distance)
        {
            best = Some((distance, angle));
        }
    }
    best
}

/// Golden-section refinement of the angle around one sample.
fn refine_conic_angle(
    parameterization: &geodesic_core::LocusParameterization,
    cursor: geodesic_core::RealAffinePoint,
    best_angle: f64,
    step: f64,
) -> f64 {
    let mut low = (best_angle - step).max(-std::f64::consts::FRAC_PI_2);
    let mut high = (best_angle + step).min(std::f64::consts::FRAC_PI_2);
    let mut first = high - GOLDEN_RATIO_COMPLEMENT * (high - low);
    let mut second = low + GOLDEN_RATIO_COMPLEMENT * (high - low);
    let mut first_distance =
        conic_distance_at(parameterization, cursor, first).unwrap_or(f64::INFINITY);
    let mut second_distance =
        conic_distance_at(parameterization, cursor, second).unwrap_or(f64::INFINITY);
    for _ in 0..CONIC_PARAMETER_REFINEMENTS {
        if first_distance <= second_distance {
            high = second;
            second = first;
            second_distance = first_distance;
            first = high - GOLDEN_RATIO_COMPLEMENT * (high - low);
            first_distance =
                conic_distance_at(parameterization, cursor, first).unwrap_or(f64::INFINITY);
        } else {
            low = first;
            first = second;
            first_distance = second_distance;
            second = low + GOLDEN_RATIO_COMPLEMENT * (high - low);
            second_distance =
                conic_distance_at(parameterization, cursor, second).unwrap_or(f64::INFINITY);
        }
    }
    f64::midpoint(low, high)
}

pub(crate) fn next_tool_label(construction: &Construction, tool: ActiveTool) -> Option<Label> {
    next_tool_labels(construction, tool, 1)?.first().cloned()
}

/// Reserves `count` fresh labels with the tool's prefix.
pub(crate) fn next_tool_labels(
    construction: &Construction,
    tool: ActiveTool,
    count: u32,
) -> Option<Vec<Label>> {
    next_prefixed_labels(construction, tool.label_prefix(), count)
}

fn next_prefixed_labels(
    construction: &Construction,
    prefix: &str,
    count: u32,
) -> Option<Vec<Label>> {
    let mut labels = Vec::new();
    for index in 1_u32.. {
        if u32::try_from(labels.len()).ok()? >= count {
            break;
        }
        let label = Label::parse(format!("{prefix}_{index}")).ok()?;
        if construction.contains_label(&label) {
            continue;
        }
        labels.push(label);
    }
    Some(labels)
}

/// Adds a regular polygon and one dependent point per generated vertex.
///
/// The polygon and its vertex points form one undo unit. Returns the vertex
/// labels, or an error message when a label or command is unavailable.
pub(crate) fn add_regular_polygon(
    construction: &mut Construction,
    label: &Label,
    first: &Label,
    second: &Label,
    sides: u32,
) -> Result<Vec<Label>, String> {
    let count = sides.saturating_sub(2);
    let vertices = next_prefixed_labels(construction, "vertex", count)
        .ok_or_else(|| "unable to create vertex labels".to_owned())?;
    let mut commands = Vec::with_capacity(vertices.len() + 1);
    commands.push(GeoCommand::AddRegularPolygon {
        label: label.clone(),
        first: first.clone(),
        second: second.clone(),
        sides,
    });
    for (offset, vertex) in vertices.iter().enumerate() {
        let index =
            3 + u32::try_from(offset).map_err(|_| "too many polygon vertices".to_owned())?;
        commands.push(GeoCommand::AddRegularPolygonVertex {
            label: vertex.clone(),
            polygon: label.clone(),
            index,
        });
    }
    construction
        .apply_batch(commands)
        .map_err(|error| error.to_string())?;
    Ok(vertices)
}

/// Completes a generic construction once its inputs are collected.
fn finish_generic_tool(state: &mut GuiState, inputs: &[Label], world: Vec2) {
    if state.active_tool == ActiveTool::RegularPolygon {
        state.regular_polygon_input = Some((inputs[0].clone(), inputs[1].clone()));
        state.regular_polygon_sides = 4;
        "enter the number of vertices".clone_into(&mut state.message);
        return;
    }
    let Some(label) = next_tool_label(&state.project.construction, state.active_tool) else {
        "error: unable to create an object label".clone_into(&mut state.message);
        return;
    };
    let command = if let Some(command) = straight_tool_command(state.active_tool, &label, inputs) {
        command
    } else if let Some(command) = bisector_tool_command(state.active_tool, &label, inputs) {
        command
    } else if let Some(command) = circular_tool_command(state.active_tool, &label, inputs) {
        command
    } else if let Some(command) = conic_tool_command(state.active_tool, &label, inputs) {
        command
    } else if let Some(command) = transform_tool_command(state, &label, inputs) {
        command
    } else if let Some(command) = locus_tool_command(state, &label, inputs, world) {
        command
    } else {
        return;
    };
    commit_tool_command(state, &label, command);
}

/// Commands for tools that build a straight object from two inputs.
fn straight_tool_command(tool: ActiveTool, label: &Label, inputs: &[Label]) -> Option<GeoCommand> {
    Some(match tool {
        ActiveTool::Line => GeoCommand::AddLineThrough {
            label: label.clone(),
            first: inputs[0].clone(),
            second: inputs[1].clone(),
        },
        ActiveTool::Segment => GeoCommand::AddSegment {
            label: label.clone(),
            start: inputs[0].clone(),
            end: inputs[1].clone(),
        },
        ActiveTool::Ray => GeoCommand::AddRay {
            label: label.clone(),
            origin: inputs[0].clone(),
            through: inputs[1].clone(),
        },
        ActiveTool::Vector => GeoCommand::AddVector {
            label: label.clone(),
            start: inputs[0].clone(),
            end: inputs[1].clone(),
        },
        ActiveTool::Parallel => GeoCommand::AddParallelThrough {
            label: label.clone(),
            point: inputs[0].clone(),
            line: inputs[1].clone(),
        },
        ActiveTool::Perpendicular => GeoCommand::AddPerpendicularThrough {
            label: label.clone(),
            point: inputs[0].clone(),
            line: inputs[1].clone(),
        },
        _ => return None,
    })
}

/// Commands for tools that build a midpoint or bisector.
fn bisector_tool_command(tool: ActiveTool, label: &Label, inputs: &[Label]) -> Option<GeoCommand> {
    Some(match tool {
        ActiveTool::Midpoint => GeoCommand::AddMidpoint {
            label: label.clone(),
            first: inputs[0].clone(),
            second: inputs[1].clone(),
        },
        ActiveTool::PerpendicularBisector => GeoCommand::AddPerpendicularBisector {
            label: label.clone(),
            first: inputs[0].clone(),
            second: inputs[1].clone(),
        },
        ActiveTool::AngleBisector => GeoCommand::AddAngleBisector {
            label: label.clone(),
            first: inputs[0].clone(),
            vertex: inputs[1].clone(),
            second: inputs[2].clone(),
        },
        _ => return None,
    })
}

/// Commands for tools that build a circle, arc, or sector.
fn circular_tool_command(tool: ActiveTool, label: &Label, inputs: &[Label]) -> Option<GeoCommand> {
    Some(match tool {
        ActiveTool::CircleCenterPoint => GeoCommand::AddCircleCenterPoint {
            label: label.clone(),
            center: inputs[0].clone(),
            point: inputs[1].clone(),
        },
        ActiveTool::CircleThreePoints => GeoCommand::AddCircleThreePoints {
            label: label.clone(),
            first: inputs[0].clone(),
            second: inputs[1].clone(),
            third: inputs[2].clone(),
        },
        ActiveTool::CircularArc => GeoCommand::AddCircularArc {
            label: label.clone(),
            center: inputs[0].clone(),
            start: inputs[1].clone(),
            end: inputs[2].clone(),
        },
        ActiveTool::CircularSector => GeoCommand::AddCircularSector {
            label: label.clone(),
            center: inputs[0].clone(),
            start: inputs[1].clone(),
            end: inputs[2].clone(),
        },
        ActiveTool::Semicircle => GeoCommand::AddSemicircle {
            label: label.clone(),
            start: inputs[0].clone(),
            end: inputs[1].clone(),
        },
        _ => return None,
    })
}

/// Commands for tools that build a conic.
fn conic_tool_command(tool: ActiveTool, label: &Label, inputs: &[Label]) -> Option<GeoCommand> {
    Some(match tool {
        ActiveTool::ConicFivePoints => GeoCommand::AddConicFivePoints {
            label: label.clone(),
            first: inputs[0].clone(),
            second: inputs[1].clone(),
            third: inputs[2].clone(),
            fourth: inputs[3].clone(),
            fifth: inputs[4].clone(),
        },
        ActiveTool::Ellipse => GeoCommand::AddEllipseFociPoint {
            label: label.clone(),
            first_focus: inputs[0].clone(),
            second_focus: inputs[1].clone(),
            point: inputs[2].clone(),
        },
        ActiveTool::Hyperbola => GeoCommand::AddHyperbolaFociPoint {
            label: label.clone(),
            first_focus: inputs[0].clone(),
            second_focus: inputs[1].clone(),
            point: inputs[2].clone(),
        },
        ActiveTool::Parabola => GeoCommand::AddParabolaFocusDirectrix {
            label: label.clone(),
            focus: inputs[0].clone(),
            directrix: inputs[1].clone(),
        },
        _ => return None,
    })
}

/// Commands for tools that map an object through a transform.
fn transform_tool_command(state: &GuiState, label: &Label, inputs: &[Label]) -> Option<GeoCommand> {
    let transform = match state.active_tool {
        ActiveTool::ReflectLine => TransformDefinition::ReflectLine {
            axis: inputs[1].clone(),
        },
        ActiveTool::ReflectPoint => TransformDefinition::ReflectPoint {
            center: inputs[1].clone(),
        },
        ActiveTool::Translate => TransformDefinition::Translate {
            from: inputs[1].clone(),
            to: inputs[2].clone(),
        },
        ActiveTool::Rotate => match state.similarity_source {
            SimilaritySourceChoice::CenterPair => TransformDefinition::Rotate {
                center: inputs[1].clone(),
                from: inputs[2].clone(),
                to: inputs[3].clone(),
            },
            SimilaritySourceChoice::TwoPairs => TransformDefinition::RotatePairs {
                first: inputs[1].clone(),
                first_image: inputs[2].clone(),
                second: inputs[3].clone(),
                second_image: inputs[4].clone(),
            },
        },
        ActiveTool::Dilate => TransformDefinition::Dilate {
            center: inputs[1].clone(),
            from: inputs[2].clone(),
            to: inputs[3].clone(),
        },
        _ => return None,
    };
    Some(GeoCommand::AddTransformed {
        label: label.clone(),
        object: inputs[0].clone(),
        transform,
    })
}

/// The point-on-locus command, whose parameter comes from the clicked position.
fn locus_tool_command(
    state: &mut GuiState,
    label: &Label,
    inputs: &[Label],
    world: Vec2,
) -> Option<GeoCommand> {
    if state.active_tool != ActiveTool::PointOnLocus {
        return None;
    }
    let Some(parameter) = locus_parameter(&state.project.construction, &inputs[0], world) else {
        "point on this locus is not supported".clone_into(&mut state.message);
        return None;
    };
    Some(GeoCommand::AddPointOnLocus {
        label: label.clone(),
        locus: inputs[0].clone(),
        parameter: LocusParameter::real(parameter),
    })
}

/// Applies a finished construction and reports it.
fn commit_tool_command(state: &mut GuiState, label: &Label, command: GeoCommand) {
    match state.project.construction.apply(command) {
        Ok(()) => {
            state.select_only(label.clone());
            state.message = format!(
                "created {} {label}",
                state.active_tool.name().to_lowercase(),
            );
            state.sync_lisp_draft();
        }
        Err(error) => state.message = format!("error: {error}"),
    }
}
