//! Point-trajectory incidence for evaluated geometric objects.

use std::f64::consts::TAU;

use crate::{
    AffineCircularArc, AffineCircularSector, GeometricObject, ProjectiveLine, ProjectivePoint,
    RealAffinePoint, Renderability, STANDARD_PRECISION, real_affine_point,
};

impl GeometricObject {
    /// Returns whether `point` lies on this object's locus within the
    /// centralized standard tolerance.
    ///
    /// Lines and conics accept complex points; bounded and filled loci require
    /// a real finite affine point.
    #[must_use]
    pub fn is_incident_with(&self, point: ProjectivePoint) -> bool {
        match self {
            Self::Point(_) | Self::Measurement(_) => false,
            Self::Line(line) => line.is_incident_with(point),
            Self::Conic(conic) => conic.is_incident_with(point),
            Self::Segment(segment) => {
                bounded_incidence(segment.start, segment.end, point, 0.0, 1.0)
            }
            Self::Ray(ray) => bounded_incidence(ray.origin, ray.through, point, 0.0, f64::INFINITY),
            Self::Vector(vector) => bounded_incidence(vector.start, vector.end, point, 0.0, 1.0),
            Self::CircularArc(arc) => arc_incidence(*arc, point),
            Self::CircularSector(sector) => sector_contains(*sector, point),
            Self::FilledPolygon(polygon) => {
                real_affine_point(point).is_ok_and(|point| polygon.contains(point))
            }
        }
    }
}

/// Returns the visible span of a line determined by its marked points.
///
/// Non-incident points are ignored. Both endpoints extend `extension` world
/// units beyond the outermost marks; a single mark yields a centred segment.
/// Returns `None` without a real affine line, without incident marks, or for an
/// invalid extension.
#[must_use]
pub fn marked_line_span(
    line: ProjectiveLine,
    points: impl IntoIterator<Item = ProjectivePoint>,
    extension: f64,
) -> Option<(RealAffinePoint, RealAffinePoint)> {
    if !extension.is_finite() || extension < 0.0 {
        return None;
    }
    if !matches!(line.renderability(), Renderability::Renderable(_)) {
        return None;
    }
    let mut parameters = points
        .into_iter()
        .filter(|point| line.is_incident_with(*point))
        .map(real_affine_point)
        .filter_map(Result::ok)
        .filter_map(|point| line.affine_parameter(point));
    let first = parameters.next()?;
    let (low, high) = parameters.fold((first, first), |(low, high), parameter| {
        (f64::min(low, parameter), f64::max(high, parameter))
    });
    let start = line
        .affine_point_at((low - extension).into())
        .ok()
        .map(real_affine_point)
        .and_then(Result::ok)?;
    let end = line
        .affine_point_at((high + extension).into())
        .ok()
        .map(real_affine_point)
        .and_then(Result::ok)?;
    Some((start, end))
}

/// Incidence with a bounded or directional straight locus.
fn bounded_incidence(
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
    if parameter < minimum - STANDARD_PRECISION || parameter > maximum + STANDARD_PRECISION {
        return false;
    }
    let clamped = parameter.clamp(minimum, maximum);
    let closest = RealAffinePoint {
        x: start.x + clamped * dx,
        y: start.y + clamped * dy,
    };
    closest.distance_to(point) <= STANDARD_PRECISION
}

/// Polar angle of `point` around `center`.
fn angle_of(center: RealAffinePoint, point: RealAffinePoint) -> f64 {
    (point.y - center.y).atan2(point.x - center.x)
}

/// Counterclockwise sweep from `start` to `end`, in `(0, TAU]`.
fn sweep(center: RealAffinePoint, start: RealAffinePoint, end: RealAffinePoint) -> f64 {
    let mut sweep = angle_of(center, end) - angle_of(center, start);
    while sweep <= 0.0 {
        sweep += TAU;
    }
    sweep
}

/// Whether `point` lies in the counterclockwise angular range of the sweep.
fn angle_within_sweep(
    center: RealAffinePoint,
    start: RealAffinePoint,
    end: RealAffinePoint,
    point: RealAffinePoint,
) -> bool {
    let radius = center.distance_to(start);
    let tolerance = if radius > STANDARD_PRECISION {
        (STANDARD_PRECISION / radius).min(0.1)
    } else {
        0.1
    };
    let mut angle = angle_of(center, point) - angle_of(center, start);
    while angle < 0.0 {
        angle += TAU;
    }
    angle <= sweep(center, start, end) + tolerance
}

fn arc_incidence(arc: AffineCircularArc, point: ProjectivePoint) -> bool {
    let Ok(point) = real_affine_point(point) else {
        return false;
    };
    let radius = arc.center.distance_to(arc.start);
    if radius <= STANDARD_PRECISION
        || (arc.center.distance_to(point) - radius).abs() > STANDARD_PRECISION
    {
        return false;
    }
    angle_within_sweep(arc.center, arc.start, arc.end, point)
}

/// A filled sector contains its interior, radial edges, apex, and arc boundary.
fn sector_contains(sector: AffineCircularSector, point: ProjectivePoint) -> bool {
    let Ok(point) = real_affine_point(point) else {
        return false;
    };
    let radius = sector.center.distance_to(sector.start);
    if radius <= STANDARD_PRECISION
        || sector.center.distance_to(point) > radius + STANDARD_PRECISION
    {
        return false;
    }
    if sector.center.distance_to(point) <= STANDARD_PRECISION {
        return true;
    }
    angle_within_sweep(sector.center, sector.start, sector.end, point)
}

#[cfg(test)]
mod tests {
    use super::marked_line_span;
    use crate::{
        AffineCircularArc, AffineCircularSector, AffineRay, AffineSegment, AffineVector,
        GeometricObject, ProjectiveLine, ProjectivePoint, RealAffinePoint,
    };

    fn point(x: f64, y: f64) -> ProjectivePoint {
        ProjectivePoint::real_affine(x, y)
    }

    fn affine(x: f64, y: f64) -> RealAffinePoint {
        RealAffinePoint { x, y }
    }

    #[test]
    fn line_incidence_accepts_complex_points() {
        let line = ProjectiveLine::new(0.0.into(), 1.0.into(), 0.0.into()).expect("line");
        let object = GeometricObject::Line(line);
        assert!(object.is_incident_with(point(3.0, 0.0)));
        assert!(!object.is_incident_with(point(3.0, 1.0)));
    }

    #[test]
    fn bounded_loci_require_the_parameter_range_and_the_locus() {
        let segment = GeometricObject::Segment(AffineSegment {
            start: affine(0.0, 0.0),
            end: affine(2.0, 0.0),
        });
        assert!(segment.is_incident_with(point(1.0, 0.0)));
        assert!(segment.is_incident_with(point(0.0, 0.0)));
        assert!(!segment.is_incident_with(point(3.0, 0.0)));
        assert!(!segment.is_incident_with(point(1.0, 0.5)));

        let ray = GeometricObject::Ray(AffineRay {
            origin: affine(0.0, 0.0),
            through: affine(1.0, 0.0),
        });
        assert!(ray.is_incident_with(point(5.0, 0.0)));
        assert!(!ray.is_incident_with(point(-1.0, 0.0)));

        let vector = GeometricObject::Vector(AffineVector {
            start: affine(0.0, 0.0),
            end: affine(1.0, 1.0),
        });
        assert!(vector.is_incident_with(point(0.5, 0.5)));
        assert!(!vector.is_incident_with(point(1.5, 1.5)));
    }

    #[test]
    fn arcs_follow_the_counterclockwise_sweep_and_sectors_are_filled() {
        let arc = GeometricObject::CircularArc(AffineCircularArc {
            center: affine(0.0, 0.0),
            start: affine(1.0, 0.0),
            end: affine(0.0, 1.0),
        });
        assert!(arc.is_incident_with(point(0.0, 1.0)));
        assert!(!arc.is_incident_with(point(-1.0, 0.0)));

        let sector = GeometricObject::CircularSector(AffineCircularSector {
            center: affine(0.0, 0.0),
            start: affine(1.0, 0.0),
            end: affine(0.0, 1.0),
        });
        assert!(
            sector.is_incident_with(point(0.0, 0.0)),
            "the apex is contained",
        );
        assert!(
            sector.is_incident_with(point(0.5, 0.5)),
            "the interior is contained",
        );
        assert!(!sector.is_incident_with(point(-1.0, 0.0)));
    }

    #[test]
    fn marked_span_extends_both_ends_around_incident_marks() {
        let line = ProjectiveLine::new(0.0.into(), 1.0.into(), 0.0.into()).expect("line");
        let (start, end) = marked_line_span(
            line,
            [point(0.0, 0.0), point(4.0, 0.0), point(2.0, 1.0)],
            1.0,
        )
        .expect("span");
        let mut xs = [start.x, end.x];
        xs.sort_by(f64::total_cmp);
        assert_eq!(xs, [-1.0, 5.0]);
        assert_eq!((start.y, end.y), (0.0, 0.0));
    }

    #[test]
    fn marked_span_centers_a_single_mark_and_rejects_an_empty_set() {
        let line = ProjectiveLine::new(0.0.into(), 1.0.into(), 0.0.into()).expect("line");
        let (start, end) = marked_line_span(line, [point(2.0, 0.0)], 0.5).expect("centred span");
        assert_eq!((start.x, end.x), (1.5, 2.5));
        assert!(marked_line_span(line, [point(2.0, 1.0)], 0.5).is_none());
        assert!(marked_line_span(line, [point(2.0, 0.0)], -0.5).is_none());
    }

    #[test]
    fn marked_span_keeps_its_geometric_ends_when_the_line_is_rescaled() {
        let line = ProjectiveLine::new(0.0.into(), 1.0.into(), 0.0.into()).expect("line");
        let flipped = ProjectiveLine::new(0.0.into(), (-1.0).into(), 0.0.into()).expect("line");
        let span = |line| {
            let (start, end) =
                marked_line_span(line, [point(0.0, 0.0), point(4.0, 0.0)], 1.0).expect("span");
            let mut xs = [start.x, end.x];
            xs.sort_by(f64::total_cmp);
            xs
        };
        assert_eq!(span(line), span(flipped));
    }
}
