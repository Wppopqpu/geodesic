//! Supporting loci and the bounded path helpers they use.
//!
//! A [`SupportingLocus`] keeps the evaluated kind of a line-like or conic
//! dependency so intersections can preserve bounded-track semantics while
//! constructions that need a line use the supporting one.

use crate::projective::{line_through, real_affine_point};
use crate::{
    AffineRay, AffineSegment, ComplexProjectiveConic, GeometricObject, LocusParameter,
    ProjectiveError, ProjectiveLine, ProjectivePoint, RealAffinePoint, STANDARD_PRECISION,
};

use super::intersection::{
    conic_conic, conic_conic_with_multiplicity, line_conic, line_conic_with_multiplicity,
};

#[derive(Clone, Copy)]
pub(super) enum SupportingLocus {
    Line(ProjectiveLine),
    Segment(AffineSegment),
    Ray(AffineRay),
    Conic(ComplexProjectiveConic),
}

impl SupportingLocus {
    pub(super) fn from_object(object: &GeometricObject) -> Option<Self> {
        match object {
            GeometricObject::Line(line) => Some(Self::Line(*line)),
            GeometricObject::Segment(segment) => Some(Self::Segment(*segment)),
            GeometricObject::Ray(ray) => Some(Self::Ray(*ray)),
            GeometricObject::Conic(conic) => Some(Self::Conic(*conic)),
            GeometricObject::Point(_)
            | GeometricObject::Vector(_)
            | GeometricObject::CircularArc(_)
            | GeometricObject::CircularSector(_)
            | GeometricObject::FilledPolygon(_)
            | GeometricObject::Measurement(_) => None,
        }
    }

    pub(super) fn line(self) -> Result<ProjectiveLine, ProjectiveError> {
        match self {
            Self::Line(line) => Ok(line),
            Self::Segment(segment) => {
                line_through(segment.start.projective(), segment.end.projective())
            }
            Self::Ray(ray) => line_through(ray.origin.projective(), ray.through.projective()),
            Self::Conic(_) => Err(ProjectiveError::NonRealAffineLine),
        }
    }

    pub(super) fn contains(self, point: ProjectivePoint) -> bool {
        match self {
            Self::Line(_) => true,
            Self::Conic(conic) => conic.is_incident_with(point),
            Self::Segment(segment) => bounded_contains(segment.start, segment.end, point, 0.0, 1.0),
            Self::Ray(ray) => bounded_contains(ray.origin, ray.through, point, 0.0, f64::INFINITY),
        }
    }

    pub(super) fn intersections(
        self,
        other: Self,
    ) -> Result<Vec<ProjectivePoint>, ProjectiveError> {
        match (self, other) {
            (Self::Conic(first), Self::Conic(second)) => conic_conic(first, second),
            (Self::Conic(conic), straight) | (straight, Self::Conic(conic)) => {
                line_conic(straight.line()?, conic)
            }
            (first, second) => Ok(vec![first.line()?.intersection(second.line()?)?]),
        }
    }

    pub(super) fn intersections_with_multiplicity(
        self,
        other: Self,
    ) -> Result<Vec<(ProjectivePoint, usize)>, ProjectiveError> {
        match (self, other) {
            (Self::Conic(first), Self::Conic(second)) => {
                conic_conic_with_multiplicity(first, second)
            }
            (Self::Conic(conic), straight) | (straight, Self::Conic(conic)) => {
                line_conic_with_multiplicity(straight.line()?, conic)
            }
            (first, second) => Ok(vec![(first.line()?.intersection(second.line()?)?, 1)]),
        }
    }

    pub(super) fn point_at(
        self,
        parameter: LocusParameter,
    ) -> Result<ProjectivePoint, ProjectiveError> {
        match self {
            Self::Line(line) => line.affine_point_at(parameter.value()),
            Self::Segment(segment) => Ok(interpolate(
                segment.start,
                segment.end,
                require_real_parameter(parameter)?.clamp(0.0, 1.0),
            )
            .projective()),
            Self::Ray(ray) => Ok(interpolate(
                ray.origin,
                ray.through,
                require_real_parameter(parameter)?.max(0.0),
            )
            .projective()),
            Self::Conic(conic) => conic.point_at_locus_parameter(parameter),
        }
    }
}

fn require_real_parameter(parameter: LocusParameter) -> Result<f64, ProjectiveError> {
    if parameter.is_real() {
        Ok(parameter.real_part())
    } else {
        Err(ProjectiveError::NonRealLocusParameter)
    }
}

fn interpolate(start: RealAffinePoint, end: RealAffinePoint, parameter: f64) -> RealAffinePoint {
    RealAffinePoint {
        x: start.x + (end.x - start.x) * parameter,
        y: start.y + (end.y - start.y) * parameter,
    }
}

/// Whether a point's affine projection falls within a bounded path parameter range.
fn bounded_contains(
    start: RealAffinePoint,
    end: RealAffinePoint,
    point: ProjectivePoint,
    minimum: f64,
    maximum: f64,
) -> bool {
    let Ok(point) = real_affine_point(point) else {
        return false;
    };
    let dx = end.x - start.x;
    let dy = end.y - start.y;
    let length_squared = dx.mul_add(dx, dy * dy);
    if length_squared <= STANDARD_PRECISION * STANDARD_PRECISION {
        return false;
    }
    let parameter = ((point.x - start.x).mul_add(dx, (point.y - start.y) * dy)) / length_squared;
    parameter >= minimum - STANDARD_PRECISION && parameter <= maximum + STANDARD_PRECISION
}
