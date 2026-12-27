use crate::geodesic_core::{GeometricObject, GeometrySnapshot, Label, ObjectDefinition};
use bevy::prelude::*;

use crate::state::{ActiveTool, GuiState, SimilaritySourceChoice};

use super::super::selection::canvas_candidates;
use super::intersection::{best_intersection_pair, is_intersectable};

/// What the next canvas input of a tool must be.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum NextParameter {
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
    /// A conic.
    Conic,
    /// A point, supporting line, or conic accepted as the first polar input.
    PolarSource,
    /// A filled polygon.
    FilledPolygon,
    /// An object the transform tools can map.
    Transformable,
    /// Any object.
    Any,
}

/// How many canvas inputs the active tool needs before it commits.
pub(super) fn required_inputs(state: &GuiState) -> usize {
    match state.active_tool {
        ActiveTool::Rotate => match state.similarity_source {
            SimilaritySourceChoice::CenterPair => 4,
            SimilaritySourceChoice::TwoPairs => 5,
        },
        tool => tool.input_count(),
    }
}

/// The next parameter the active tool expects.
pub(super) fn next_parameter(state: &GuiState) -> NextParameter {
    match state.active_tool {
        ActiveTool::Move | ActiveTool::Mark | ActiveTool::Visibility => NextParameter::Any,
        ActiveTool::Point | ActiveTool::PointOnLocus | ActiveTool::Intersection => {
            NextParameter::Locus
        }
        ActiveTool::Tangent if state.tool_inputs.is_empty() => NextParameter::Point,
        ActiveTool::Polar if state.tool_inputs.is_empty() => NextParameter::PolarSource,
        ActiveTool::Tangent | ActiveTool::Polar => NextParameter::Conic,
        ActiveTool::PolygonArea => NextParameter::FilledPolygon,
        tool if tool.is_transform() && state.tool_inputs.is_empty() => NextParameter::Transformable,
        ActiveTool::ReflectLine => NextParameter::SupportingLocus,
        ActiveTool::Midpoint if state.tool_inputs.is_empty() => NextParameter::PointOrConic,
        ActiveTool::Parallel
        | ActiveTool::Perpendicular
        | ActiveTool::PerpendicularFoot
        | ActiveTool::Parabola
            if !state.tool_inputs.is_empty() =>
        {
            NextParameter::SupportingLocus
        }
        ActiveTool::Segment
        | ActiveTool::EtcCenter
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
        | ActiveTool::CircleDiameter
        | ActiveTool::CircleThreePoints
        | ActiveTool::Ellipse
        | ActiveTool::Hyperbola
        | ActiveTool::ConicFivePoints
        | ActiveTool::Parallel
        | ActiveTool::Perpendicular
        | ActiveTool::PerpendicularFoot
        | ActiveTool::Parabola
        | ActiveTool::Midpoint => NextParameter::Point,
    }
}

pub(super) fn accepts_parameter(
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
        NextParameter::RealAffinePoint => match object {
            Some(GeometricObject::Point(point)) if state.active_tool == ActiveTool::EtcCenter => {
                crate::geodesic_core::real_affine_point(*point).is_ok()
            }
            Some(GeometricObject::Point(_)) => true,
            _ => false,
        },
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
        NextParameter::Conic => matches!(object, Some(GeometricObject::Conic(_))),
        NextParameter::PolarSource => matches!(
            object,
            Some(
                GeometricObject::Point(_)
                    | GeometricObject::Line(_)
                    | GeometricObject::Segment(_)
                    | GeometricObject::Ray(_)
                    | GeometricObject::Conic(_)
            ),
        ),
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
pub(super) fn select_transformable_object(
    state: &GuiState,
    world: Vec2,
    camera_scale: f32,
) -> Option<Label> {
    let snapshot = state.project.construction.evaluate().ok()?;
    canvas_candidates(&state.project, world, camera_scale, state.selection_radius)
        .into_iter()
        .find(|label| {
            snapshot
                .object(label)
                .is_some_and(|object| is_transformable_object(&object))
        })
}

pub(in crate::canvas) fn tool_hover_target(
    state: &GuiState,
    world: Vec2,
    camera_scale: f32,
    alt: bool,
) -> Vec<crate::geodesic_core::Label> {
    if state.active_tool == ActiveTool::RegularPolygon && state.tool_inputs.len() >= 2 {
        return Vec::new();
    }
    let parameter = next_parameter(state);
    let Ok(snapshot) = state.project.construction.evaluate() else {
        return Vec::new();
    };
    let candidates = canvas_candidates(&state.project, world, camera_scale, state.selection_radius);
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
pub(super) fn is_area_target(state: &GuiState, label: &crate::geodesic_core::Label) -> bool {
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
