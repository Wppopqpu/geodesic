use crate::geodesic_core::{
    GeoCommand, GeometricObject, LocusParameter, ObjectDefinition, ProjectivePoint,
    parallel_through,
};
use bevy::prelude::*;

use crate::state::{DragPreview, DragTarget};

use super::tools::locus_parameter;

pub(super) fn drag_preview(
    construction: &crate::geodesic_core::Construction,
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
    construction: &mut crate::geodesic_core::Construction,
    target: DragTarget,
    world: Vec2,
    preview: Option<&crate::geodesic_core::Construction>,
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
    let result = match preview {
        Some(preview) => construction.apply_with_preview(command, preview),
        None => construction.apply(command),
    };
    result
        .map(|()| message.to_owned())
        .map_err(|error| error.to_string())
}

impl DragPreview {
    pub(super) fn command(&self) -> GeoCommand {
        match self {
            Self::Point { label, point } => GeoCommand::MovePoint {
                label: label.clone(),
                point: *point,
            },
            Self::Line { label, line } => GeoCommand::MoveLine {
                label: label.clone(),
                line: *line,
            },
            Self::ConstrainedPoint {
                label, parameter, ..
            } => GeoCommand::MovePointOnLocus {
                label: label.clone(),
                parameter: LocusParameter::real(*parameter),
            },
            Self::Polygon { label, delta } => GeoCommand::TranslateFilledPolygon {
                label: label.clone(),
                dx: f64::from(delta.x),
                dy: f64::from(delta.y),
            },
        }
    }
}

pub(super) fn drag_target(
    construction: &crate::geodesic_core::Construction,
    label: &crate::geodesic_core::Label,
    world: Vec2,
) -> Option<DragTarget> {
    let definition = construction
        .definitions()
        .find_map(|(candidate, definition)| (candidate == label).then_some(definition))?;
    let origin = world;
    match definition {
        ObjectDefinition::FreePoint(_) => Some(DragTarget::Point(label.clone())),
        ObjectDefinition::PointOnLocus { locus, .. } => Some(DragTarget::ConstrainedPoint {
            label: label.clone(),
            locus: locus.clone(),
        }),
        ObjectDefinition::FreeLine(line) => Some(DragTarget::Line {
            label: label.clone(),
            line: *line,
        }),
        ObjectDefinition::FilledPolygon { vertices } if all_free_points(construction, vertices) => {
            Some(DragTarget::Polygon {
                label: label.clone(),
                origin,
            })
        }
        ObjectDefinition::RegularPolygon { first, second, .. }
            if first != second && all_free_points(construction, [first, second]) =>
        {
            Some(DragTarget::Polygon {
                label: label.clone(),
                origin,
            })
        }
        _ => None,
    }
}

/// Whether every label names a free point, so the whole polygon can be dragged.
fn all_free_points<'a>(
    construction: &crate::geodesic_core::Construction,
    labels: impl IntoIterator<Item = &'a crate::geodesic_core::Label>,
) -> bool {
    labels.into_iter().all(|label| {
        construction.definitions().any(|(candidate, definition)| {
            candidate == label && matches!(definition, ObjectDefinition::FreePoint(_))
        })
    })
}
