use bevy::prelude::*;
use geodesic_core::{
    GeoCommand, GeometricObject, LocusParameter, ObjectDefinition, ProjectivePoint,
    parallel_through,
};

use crate::state::{DragPreview, DragTarget};

use super::tools::locus_parameter;

pub(super) fn drag_preview(
    construction: &geodesic_core::Construction,
    target: &DragTarget,
    world: Vec2,
) -> Option<DragPreview> {
    match target {
        DragTarget::Point(label) => Some(DragPreview::Point {
            label: label.clone(),
            point: ProjectivePoint::real_affine(f64::from(world.x), f64::from(world.y)),
        }),
        DragTarget::ConstrainedPoint { label, locus } => {
            let parameter = locus_parameter(construction, locus, world)?;
            let snapshot = construction
                .evaluate_preview(GeoCommand::MovePointOnLocus {
                    label: label.clone(),
                    parameter: LocusParameter::real(parameter),
                })
                .ok()?;
            let GeometricObject::Point(_) = snapshot.object(label)? else {
                return None;
            };
            Some(DragPreview::ConstrainedPoint {
                label: label.clone(),
                parameter,
            })
        }
        DragTarget::Line { label, line } => parallel_through(
            ProjectivePoint::real_affine(f64::from(world.x), f64::from(world.y)),
            *line,
        )
        .ok()
        .map(|line| DragPreview::Line {
            label: label.clone(),
            line,
        }),
        DragTarget::Polygon { label, origin } => Some(DragPreview::Polygon {
            label: label.clone(),
            delta: world - *origin,
        }),
    }
}

pub(super) fn apply_drag(
    construction: &mut geodesic_core::Construction,
    target: DragTarget,
    world: Vec2,
) -> Result<String, String> {
    let (command, message) = match target {
        DragTarget::Point(label) => (
            GeoCommand::MovePoint {
                label,
                point: ProjectivePoint::real_affine(f64::from(world.x), f64::from(world.y)),
            },
            "moved selected point",
        ),
        DragTarget::Line { label, line } => (
            GeoCommand::MoveLine {
                label,
                line: parallel_through(
                    ProjectivePoint::real_affine(f64::from(world.x), f64::from(world.y)),
                    line,
                )
                .map_err(|error| error.to_string())?,
            },
            "moved selected line",
        ),
        DragTarget::ConstrainedPoint { label, locus } => (
            GeoCommand::MovePointOnLocus {
                label,
                parameter: LocusParameter::real(
                    locus_parameter(construction, &locus, world)
                        .ok_or_else(|| "constrained locus is unavailable".to_owned())?,
                ),
            },
            "moved constrained point",
        ),
        DragTarget::Polygon { label, origin } => (
            GeoCommand::TranslateFilledPolygon {
                label,
                dx: f64::from(world.x - origin.x),
                dy: f64::from(world.y - origin.y),
            },
            "moved selected polygon",
        ),
    };
    construction
        .apply(command)
        .map(|()| message.to_owned())
        .map_err(|error| error.to_string())
}

pub(super) fn drag_target(
    construction: &geodesic_core::Construction,
    label: &geodesic_core::Label,
    world: Vec2,
) -> Option<DragTarget> {
    construction
        .definitions()
        .find_map(|(candidate, definition)| (candidate == label).then_some(definition))
        .and_then(|definition| match definition {
            ObjectDefinition::FreePoint(_) => Some(DragTarget::Point(label.clone())),
            ObjectDefinition::PointOnLocus { locus, .. } => Some(DragTarget::ConstrainedPoint {
                label: label.clone(),
                locus: locus.clone(),
            }),
            ObjectDefinition::FreeLine(line) => Some(DragTarget::Line {
                label: label.clone(),
                line: *line,
            }),
            ObjectDefinition::FilledPolygon { vertices }
                if vertices.iter().all(|vertex| {
                    construction.definitions().any(|(candidate, definition)| {
                        candidate == vertex && matches!(definition, ObjectDefinition::FreePoint(_))
                    })
                }) =>
            {
                Some(DragTarget::Polygon {
                    label: label.clone(),
                    origin: world,
                })
            }
            ObjectDefinition::RegularPolygon { first, second, .. }
                if first != second
                    && [first, second].iter().all(|vertex| {
                        construction.definitions().any(|(candidate, definition)| {
                            candidate == *vertex
                                && matches!(definition, ObjectDefinition::FreePoint(_))
                        })
                    }) =>
            {
                Some(DragTarget::Polygon {
                    label: label.clone(),
                    origin: world,
                })
            }
            ObjectDefinition::LineThrough { .. }
            | ObjectDefinition::Intersection { .. }
            | ObjectDefinition::RemainingIntersection { .. }
            | ObjectDefinition::ConicFivePoints { .. }
            | ObjectDefinition::EllipseFociPoint { .. }
            | ObjectDefinition::HyperbolaFociPoint { .. }
            | ObjectDefinition::ParabolaFocusDirectrix { .. }
            | ObjectDefinition::ConicCenter { .. }
            | ObjectDefinition::RegularPolygonVertex { .. }
            | ObjectDefinition::ParallelThrough { .. }
            | ObjectDefinition::PerpendicularThrough { .. }
            | ObjectDefinition::Segment { .. }
            | ObjectDefinition::Ray { .. }
            | ObjectDefinition::Vector { .. }
            | ObjectDefinition::Midpoint { .. }
            | ObjectDefinition::PerpendicularBisector { .. }
            | ObjectDefinition::AngleBisector { .. }
            | ObjectDefinition::LineAngleBisector { .. }
            | ObjectDefinition::CircleCenterPoint { .. }
            | ObjectDefinition::CircleCenterRadius { .. }
            | ObjectDefinition::CircleThreePoints { .. }
            | ObjectDefinition::CircularArc { .. }
            | ObjectDefinition::CircularSector { .. }
            | ObjectDefinition::Semicircle { .. }
            | ObjectDefinition::FilledPolygon { .. }
            | ObjectDefinition::RegularPolygon { .. }
            | ObjectDefinition::PolygonArea { .. }
            | ObjectDefinition::Transformed { .. }
            | ObjectDefinition::TranslatedPolygon { .. } => None,
        })
}
