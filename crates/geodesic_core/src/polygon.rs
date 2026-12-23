//! Real-affine filled regions without independently addressable edges.

use crate::{
    ProjectiveError, ProjectivePoint, RealAffinePoint, STANDARD_PRECISION, real_affine_point,
};

/// A filled region specified by ordered real-affine vertices.
///
/// The region uses the even-odd fill rule. Its boundary is part of the region,
/// but it does not define separately labelled or selectable line objects.
#[derive(Clone, Debug, PartialEq)]
pub struct FilledPolygon {
    vertices: Vec<RealAffinePoint>,
}

/// Failure to construct a filled polygon from projective points.
#[derive(Clone, Copy, Debug, PartialEq, thiserror::Error)]
pub enum PolygonError {
    /// A polygon requires at least three vertices.
    #[error("a filled polygon requires at least three vertices")]
    TooFewVertices,
    /// The vertices do not span a two-dimensional region.
    #[error("polygon vertices must not be collinear")]
    Degenerate,
    /// A regular polygon requires a bounded number of vertices.
    #[error("a regular polygon requires between 3 and 10000 vertices")]
    InvalidVertexCount,
    /// The traversal crosses or touches itself, so simple area is ambiguous.
    #[error("polygon area is undefined for a self-intersecting boundary")]
    SelfIntersecting,
    /// The area cannot be represented as a finite floating-point number.
    #[error("polygon area is not finite")]
    NonFiniteArea,
    /// A vertex is not a real finite affine point.
    #[error("polygon vertex {index} is not a real finite affine point: {source}")]
    InvalidVertex {
        /// Zero-based index in the supplied sequence.
        index: usize,
        /// The affine conversion error.
        #[source]
        source: ProjectiveError,
    },
}

impl FilledPolygon {
    /// Returns a translated filled region.
    ///
    /// # Errors
    /// Returns [`PolygonError::Degenerate`] if translation produces non-finite coordinates.
    pub fn translated(&self, dx: f64, dy: f64) -> Result<Self, PolygonError> {
        let vertices = self
            .vertices
            .iter()
            .map(|point| RealAffinePoint {
                x: point.x + dx,
                y: point.y + dy,
            })
            .collect::<Vec<_>>();
        if vertices
            .iter()
            .any(|point| !point.x.is_finite() || !point.y.is_finite())
        {
            return Err(PolygonError::Degenerate);
        }
        Ok(Self { vertices })
    }
    /// Constructs a counterclockwise regular polygon from its first two vertices.
    ///
    /// The supplied points form the first directed side; generated vertices do
    /// not become independent geometric objects.
    ///
    /// # Errors
    ///
    /// Returns [`PolygonError`] when the vertex count is outside `3..=10000`,
    /// either input is not a real finite point, or the first side is degenerate.
    pub fn regular(
        first: ProjectivePoint,
        second: ProjectivePoint,
        count: u32,
    ) -> Result<Self, PolygonError> {
        if !(3..=10_000).contains(&count) {
            return Err(PolygonError::InvalidVertexCount);
        }
        let a = real_affine_point(first)
            .map_err(|source| PolygonError::InvalidVertex { index: 0, source })?;
        let b = real_affine_point(second)
            .map_err(|source| PolygonError::InvalidVertex { index: 1, source })?;
        let dx = b.x - a.x;
        let dy = b.y - a.y;
        if !dx.is_finite() || !dy.is_finite() || dx.hypot(dy) <= STANDARD_PRECISION {
            return Err(PolygonError::Degenerate);
        }
        let angle = std::f64::consts::TAU / f64::from(count);
        let (sin, cos) = angle.sin_cos();
        let mut points = Vec::with_capacity(count as usize);
        points.push(first);
        points.push(second);
        let (mut x, mut y) = (b.x, b.y);
        let (mut side_x, mut side_y) = (dx, dy);
        for _ in 2..count {
            (side_x, side_y) = (side_x * cos - side_y * sin, side_x * sin + side_y * cos);
            x += side_x;
            y += side_y;
            if !x.is_finite() || !y.is_finite() {
                return Err(PolygonError::Degenerate);
            }
            points.push(ProjectivePoint::real_affine(x, y));
        }
        Self::new(&points)
    }
    /// Constructs a filled region from projective vertices in traversal order.
    ///
    /// # Errors
    ///
    /// Returns [`PolygonError`] if fewer than three vertices are supplied or a
    /// vertex is non-real, infinite, or numerically uncertain in the real chart,
    /// or all vertices are collinear within the kernel tolerance.
    pub fn new(points: &[ProjectivePoint]) -> Result<Self, PolygonError> {
        if points.len() < 3 {
            return Err(PolygonError::TooFewVertices);
        }
        let vertices: Vec<_> = points
            .iter()
            .copied()
            .enumerate()
            .map(|(index, point)| {
                real_affine_point(point)
                    .map_err(|source| PolygonError::InvalidVertex { index, source })
            })
            .collect::<Result<_, _>>()?;
        let origin = vertices[0];
        let Some(base) = vertices
            .iter()
            .copied()
            .find(|point| point.distance_to(origin) > STANDARD_PRECISION)
        else {
            return Err(PolygonError::Degenerate);
        };
        let dx = base.x - origin.x;
        let dy = base.y - origin.y;
        let length = dx.hypot(dy);
        if !vertices.iter().any(|point| {
            ((point.x - origin.x) * (dy / length) - (point.y - origin.y) * (dx / length)).abs()
                > STANDARD_PRECISION
        }) {
            return Err(PolygonError::Degenerate);
        }
        Ok(Self { vertices })
    }

    /// Returns the vertices in their original traversal order.
    #[must_use]
    pub fn vertices(&self) -> &[RealAffinePoint] {
        &self.vertices
    }

    /// Returns the nonnegative area of a simple polygon.
    ///
    /// # Errors
    ///
    /// Returns [`PolygonError::SelfIntersecting`] for crossings or touching
    /// nonadjacent sides and [`PolygonError::NonFiniteArea`] on overflow.
    pub fn area(&self) -> Result<f64, PolygonError> {
        self.ensure_simple()?;
        let area = self.signed_double_area().abs() * 0.5;
        if area.is_finite() {
            Ok(area)
        } else {
            Err(PolygonError::NonFiniteArea)
        }
    }

    /// Rejects crossings or touching nonadjacent sides of the boundary.
    fn ensure_simple(&self) -> Result<(), PolygonError> {
        let vertices = &self.vertices;
        let count = vertices.len();
        for first in 0..count {
            let a = vertices[first];
            let b = vertices[(first + 1) % count];
            if a.distance_to(b) <= STANDARD_PRECISION {
                return Err(PolygonError::SelfIntersecting);
            }
            for second in first + 1..count {
                if second == first + 1 || (first == 0 && second == count - 1) {
                    continue;
                }
                let c = vertices[second];
                let d = vertices[(second + 1) % count];
                if segments_intersect(a, b, c, d) {
                    return Err(PolygonError::SelfIntersecting);
                }
            }
        }
        Ok(())
    }

    /// Twice the signed area around the first vertex.
    fn signed_double_area(&self) -> f64 {
        let vertices = &self.vertices;
        let origin = vertices[0];
        let mut sum = 0.0;
        for index in 1..vertices.len() - 1 {
            let a = vertices[index];
            let b = vertices[index + 1];
            sum += (a.x - origin.x) * (b.y - origin.y) - (a.y - origin.y) * (b.x - origin.x);
        }
        sum
    }

    /// Returns whether a finite real-affine point belongs to the filled region.
    #[must_use]
    pub fn contains(&self, point: RealAffinePoint) -> bool {
        if !point.x.is_finite() || !point.y.is_finite() {
            return false;
        }
        let mut inside = false;
        let mut previous = self.vertices[self.vertices.len() - 1];
        for &current in &self.vertices {
            let dx = current.x - previous.x;
            let dy = current.y - previous.y;
            let length = dx.hypot(dy);
            if length > 0.0 {
                let along = ((point.x - previous.x) * (dx / length)
                    + (point.y - previous.y) * (dy / length))
                    .clamp(0.0, length);
                let nearest = RealAffinePoint {
                    x: previous.x + along * (dx / length),
                    y: previous.y + along * (dy / length),
                };
                if nearest.distance_to(point) <= STANDARD_PRECISION {
                    return true;
                }
            }
            if (current.y > point.y) != (previous.y > point.y)
                && point.x
                    < (previous.x - current.x) * ((point.y - current.y) / (previous.y - current.y))
                        + current.x
            {
                inside = !inside;
            }
            previous = current;
        }
        inside
    }
}

fn segments_intersect(
    a: RealAffinePoint,
    b: RealAffinePoint,
    c: RealAffinePoint,
    d: RealAffinePoint,
) -> bool {
    fn orientation(a: RealAffinePoint, b: RealAffinePoint, c: RealAffinePoint) -> f64 {
        (b.x - a.x) * (c.y - a.y) - (b.y - a.y) * (c.x - a.x)
    }
    fn on_segment(a: RealAffinePoint, b: RealAffinePoint, p: RealAffinePoint) -> bool {
        p.x >= a.x.min(b.x) - STANDARD_PRECISION
            && p.x <= a.x.max(b.x) + STANDARD_PRECISION
            && p.y >= a.y.min(b.y) - STANDARD_PRECISION
            && p.y <= a.y.max(b.y) + STANDARD_PRECISION
    }
    let ab_c = orientation(a, b, c);
    let ab_d = orientation(a, b, d);
    let cd_a = orientation(c, d, a);
    let cd_b = orientation(c, d, b);
    if [ab_c, ab_d, cd_a, cd_b]
        .iter()
        .any(|value| !value.is_finite())
    {
        return true;
    }
    let ab_tol = STANDARD_PRECISION * a.distance_to(b).max(1.0);
    let cd_tol = STANDARD_PRECISION * c.distance_to(d).max(1.0);
    ((ab_c > ab_tol && ab_d < -ab_tol) || (ab_c < -ab_tol && ab_d > ab_tol))
        && ((cd_a > cd_tol && cd_b < -cd_tol) || (cd_a < -cd_tol && cd_b > cd_tol))
        || (ab_c.abs() <= ab_tol && on_segment(a, b, c))
        || (ab_d.abs() <= ab_tol && on_segment(a, b, d))
        || (cd_a.abs() <= cd_tol && on_segment(c, d, a))
        || (cd_b.abs() <= cd_tol && on_segment(c, d, b))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn area_rejects_overlapping_adjacent_sides() {
        let points = [(0.0, 0.0), (4.0, 0.0), (2.0, 0.0), (2.0, 3.0), (0.0, 3.0)]
            .map(|(x, y)| ProjectivePoint::real_affine(x, y));
        assert_eq!(
            FilledPolygon::new(&points).expect("polygon").area(),
            Err(PolygonError::SelfIntersecting),
        );
    }

    #[test]
    fn area_accepts_collinear_vertices_on_a_boundary() {
        let points = [(0.0, 0.0), (2.0, 0.0), (4.0, 0.0), (4.0, 3.0), (0.0, 3.0)]
            .map(|(x, y)| ProjectivePoint::real_affine(x, y));
        assert!(
            (FilledPolygon::new(&points)
                .expect("polygon")
                .area()
                .expect("area")
                - 12.0)
                .abs()
                < STANDARD_PRECISION,
        );
    }

    #[test]
    fn concave_region_contains_interior_and_boundary_but_not_the_notch() {
        let points = [(0.0, 0.0), (4.0, 0.0), (4.0, 4.0), (2.0, 2.0), (0.0, 4.0)]
            .map(|(x, y)| ProjectivePoint::real_affine(x, y));
        let polygon = FilledPolygon::new(&points).expect("polygon");
        for (x, y, expected) in [
            (1.0, 1.0, true),
            (2.0, 3.0, false),
            (3.0, 3.0, true),
            (5.0, 2.0, false),
        ] {
            assert_eq!(
                polygon.contains(RealAffinePoint { x, y }),
                expected,
                "({x}, {y})",
            );
        }
        assert_eq!(polygon.vertices().len(), 5);
    }

    #[test]
    fn rejects_short_and_non_affine_inputs() {
        let origin = ProjectivePoint::real_affine(0.0, 0.0);
        assert_eq!(
            FilledPolygon::new(&[origin, origin]),
            Err(PolygonError::TooFewVertices),
        );
        let infinity = ProjectivePoint::new(1.0.into(), 0.0.into(), 0.0.into()).expect("point");
        let non_real = ProjectivePoint::new(
            crate::ComplexCoordinate::new(1.0, 1.0),
            0.0.into(),
            1.0.into(),
        )
        .expect("point");
        for point in [infinity, non_real] {
            assert!(matches!(
                FilledPolygon::new(&[origin, point, origin]),
                Err(PolygonError::InvalidVertex {
                    index: 1,
                    source: ProjectiveError::NonRealAffinePoint
                })
            ));
        }
    }

    #[test]
    fn rejects_collinear_vertices() {
        let points =
            [(0.0, 0.0), (1.0, 0.0), (2.0, 0.0)].map(|(x, y)| ProjectivePoint::real_affine(x, y));
        assert_eq!(FilledPolygon::new(&points), Err(PolygonError::Degenerate));
    }

    #[test]
    fn regular_square_uses_first_directed_side_and_no_implicit_edges() {
        let polygon = FilledPolygon::regular(
            ProjectivePoint::real_affine(0.0, 0.0),
            ProjectivePoint::real_affine(2.0, 0.0),
            4,
        )
        .expect("square");
        for (actual, (x, y)) in
            polygon
                .vertices()
                .iter()
                .zip([(0.0, 0.0), (2.0, 0.0), (2.0, 2.0), (0.0, 2.0)])
        {
            assert!(
                actual.distance_to(RealAffinePoint { x, y }) < 1e-8,
                "{actual:?}",
            );
        }
        assert_eq!(
            FilledPolygon::regular(
                ProjectivePoint::real_affine(0.0, 0.0),
                ProjectivePoint::real_affine(1.0, 0.0),
                2
            ),
            Err(PolygonError::InvalidVertexCount),
        );
        assert_eq!(
            FilledPolygon::regular(
                ProjectivePoint::real_affine(0.0, 0.0),
                ProjectivePoint::real_affine(0.0, 0.0),
                4
            ),
            Err(PolygonError::Degenerate),
        );
    }

    #[test]
    fn area_handles_concavity_orientation_and_rejects_crossings() {
        for points in [
            vec![(0.0, 0.0), (4.0, 0.0), (4.0, 4.0), (2.0, 2.0), (0.0, 4.0)],
            vec![(0.0, 4.0), (2.0, 2.0), (4.0, 4.0), (4.0, 0.0), (0.0, 0.0)],
        ] {
            let points: Vec<_> = points
                .into_iter()
                .map(|(x, y)| ProjectivePoint::real_affine(x, y))
                .collect();
            assert!(
                (FilledPolygon::new(&points)
                    .expect("polygon")
                    .area()
                    .expect("area")
                    - 12.0)
                    .abs()
                    < 1e-8,
            );
        }
        let bow = [(0.0, 0.0), (4.0, 4.0), (0.0, 4.0), (4.0, 0.0)]
            .map(|(x, y)| ProjectivePoint::real_affine(x, y));
        assert_eq!(
            FilledPolygon::new(&bow).expect("polygon").area(),
            Err(PolygonError::SelfIntersecting),
        );
    }
}
