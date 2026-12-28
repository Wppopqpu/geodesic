//! Similarity and reflection transforms defined by construction objects.
//!
//! The transform matrix is complex affine, not restricted to real entries:
//! defining points may be complex, so the direct similarity can carry complex
//! coefficients. Objects that only make sense in the real affine chart
//! (segments, rays, vectors, filled polygons) are produced only when their
//! image is real affine again.

use crate::{
    AffineRay, AffineSegment, AffineVector, ComplexCoordinate, FilledPolygon, GeometricObject,
    Label, PolygonError, ProjectiveError, ProjectiveLine, ProjectivePoint, STANDARD_PRECISION,
    real_affine_point,
};

use super::ComplexProjectiveConic;
use super::object::{CircleParameters, determinant3};

/// A transform definition stored in an [`ObjectDefinition`](super::ObjectDefinition).
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum TransformDefinition {
    /// Reflection across a line.
    ReflectLine { axis: Label },
    /// Half-turn around a point.
    ReflectPoint { center: Label },
    /// Translation from one point to another.
    Translate { from: Label, to: Label },
    /// Rotation around a center, with the angle taken from one point to another.
    Rotate {
        center: Label,
        from: Label,
        to: Label,
    },
    /// Homothety around a center.
    Dilate {
        center: Label,
        from: Label,
        to: Label,
    },
    /// Rotation determined by two corresponding point pairs.
    RotatePairs {
        first: Label,
        first_image: Label,
        second: Label,
        second_image: Label,
    },
}

impl TransformDefinition {
    /// Every construction object this transform reads.
    #[must_use]
    pub fn dependencies(&self) -> Vec<&Label> {
        match self {
            Self::ReflectLine { axis } => vec![axis],
            Self::ReflectPoint { center } => vec![center],
            Self::Translate { from, to } => vec![from, to],
            Self::Rotate { center, from, to } | Self::Dilate { center, from, to } => {
                vec![center, from, to]
            }
            Self::RotatePairs {
                first,
                first_image,
                second,
                second_image,
            } => vec![first, first_image, second, second_image],
        }
    }
}

/// Failure while applying a transform to an evaluated object.
#[derive(Clone, Debug, PartialEq, thiserror::Error)]
pub enum TransformError {
    /// The object kind has no transformed representation.
    #[error("object kind cannot be transformed")]
    UnsupportedObject,
    /// The projective image is undefined.
    #[error(transparent)]
    Projective(#[from] ProjectiveError),
    /// The transformed polygon is invalid.
    #[error(transparent)]
    Polygon(#[from] PolygonError),
}

/// An invertible complex affine map in homogeneous coordinates.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ComplexAffineTransform {
    matrix: [[ComplexCoordinate; 3]; 3],
}

/// The two affine coordinates of a finite projective point.
///
/// # Errors
///
/// Returns [`ProjectiveError::InfiniteAffinePoint`] for a point at infinity and
/// [`ProjectiveError::NonFiniteCoordinates`] for non-finite coordinates.
pub(crate) fn affine_coordinates(
    point: ProjectivePoint,
) -> Result<(ComplexCoordinate, ComplexCoordinate), ProjectiveError> {
    let [x, y, z] = crate::projective::normalized(point.coordinates())?;
    if z.norm() == 0.0 {
        return Err(ProjectiveError::InfiniteAffinePoint);
    }
    let coordinates = (x / z, y / z);
    if [coordinates.0, coordinates.1]
        .iter()
        .all(|value| value.re.is_finite() && value.im.is_finite())
    {
        Ok(coordinates)
    } else {
        Err(ProjectiveError::NonFiniteCoordinates)
    }
}

impl ComplexAffineTransform {
    fn homogeneous(matrix: [[ComplexCoordinate; 3]; 3]) -> Self {
        Self { matrix }
    }

    /// The direct similarity `(x, y) -> (alpha x - beta y + tx, beta x + alpha y + ty)`.
    fn similarity(
        alpha: ComplexCoordinate,
        beta: ComplexCoordinate,
        offset: (ComplexCoordinate, ComplexCoordinate),
    ) -> Self {
        let zero = ComplexCoordinate::new(0.0, 0.0);
        let one = ComplexCoordinate::new(1.0, 0.0);
        Self::homogeneous([
            [alpha, -beta, offset.0],
            [beta, alpha, offset.1],
            [zero, zero, one],
        ])
    }

    /// The direct similarity selected by a center and a corresponding pair.
    ///
    /// The pair fixes both the angle and the length ratio.
    ///
    /// # Errors
    ///
    /// Returns [`ProjectiveError::CoincidentAffinePoints`] when the center and
    /// the source point coincide.
    pub fn from_center_pair(
        center: ProjectivePoint,
        from: ProjectivePoint,
        to: ProjectivePoint,
    ) -> Result<Self, ProjectiveError> {
        let center = affine_coordinates(center)?;
        let from = affine_coordinates(from)?;
        let to = affine_coordinates(to)?;
        let source = (from.0 - center.0, from.1 - center.1);
        let target = (to.0 - center.0, to.1 - center.1);
        let (alpha, beta) = solve_similarity(source, target)?;
        let mapped_center = (
            alpha * center.0 - beta * center.1,
            beta * center.0 + alpha * center.1,
        );
        Ok(Self::similarity(
            alpha,
            beta,
            (center.0 - mapped_center.0, center.1 - mapped_center.1),
        ))
    }

    /// The homothety selected by a center and a corresponding pair.
    ///
    /// Only the length ratio is kept; the angle is discarded.
    ///
    /// # Errors
    ///
    /// Returns [`ProjectiveError::CoincidentAffinePoints`] when the center and
    /// the source point coincide.
    pub fn dilate(
        center: ProjectivePoint,
        from: ProjectivePoint,
        to: ProjectivePoint,
    ) -> Result<Self, ProjectiveError> {
        let center = affine_coordinates(center)?;
        let from = affine_coordinates(from)?;
        let to = affine_coordinates(to)?;
        let source = (from.0 - center.0, from.1 - center.1);
        let target = (to.0 - center.0, to.1 - center.1);
        let (alpha, beta) = solve_similarity(source, target)?;
        let scale = ComplexCoordinate::new((alpha + ComplexCoordinate::i() * beta).norm(), 0.0);
        Ok(Self::similarity(
            scale,
            ComplexCoordinate::new(0.0, 0.0),
            (center.0 - scale * center.0, center.1 - scale * center.1),
        ))
    }

    /// The direct similarity taking two point pairs onto each other.
    ///
    /// # Errors
    ///
    /// Returns [`ProjectiveError::CoincidentAffinePoints`] when the two source
    /// points coincide.
    pub fn from_pairs(
        first: ProjectivePoint,
        first_image: ProjectivePoint,
        second: ProjectivePoint,
        second_image: ProjectivePoint,
    ) -> Result<Self, ProjectiveError> {
        let first = affine_coordinates(first)?;
        let first_image = affine_coordinates(first_image)?;
        let second = affine_coordinates(second)?;
        let second_image = affine_coordinates(second_image)?;
        let source = (first.0 - second.0, first.1 - second.1);
        let target = (
            first_image.0 - second_image.0,
            first_image.1 - second_image.1,
        );
        let (alpha, beta) = solve_similarity(source, target)?;
        let mapped_first = (
            alpha * first.0 - beta * first.1,
            beta * first.0 + alpha * first.1,
        );
        Ok(Self::similarity(
            alpha,
            beta,
            (
                first_image.0 - mapped_first.0,
                first_image.1 - mapped_first.1,
            ),
        ))
    }

    /// Reflection across a projective line.
    ///
    /// # Errors
    ///
    /// Returns [`ProjectiveError::DegenerateAffineAngle`] for an isotropic line
    /// (`a^2 + b^2 = 0`).
    pub fn reflection(axis: ProjectiveLine) -> Result<Self, ProjectiveError> {
        let [a, b, c] = axis.coefficients();
        let squared = a * a + b * b;
        if squared.norm() <= STANDARD_PRECISION {
            return Err(ProjectiveError::DegenerateAffineAngle);
        }
        let two = ComplexCoordinate::new(2.0, 0.0);
        let one = ComplexCoordinate::new(1.0, 0.0);
        let zero = ComplexCoordinate::new(0.0, 0.0);
        Ok(Self::homogeneous([
            [
                one - two * a * a / squared,
                -two * a * b / squared,
                -two * a * c / squared,
            ],
            [
                -two * a * b / squared,
                one - two * b * b / squared,
                -two * b * c / squared,
            ],
            [zero, zero, one],
        ]))
    }

    /// Half-turn around a finite affine point.
    ///
    /// # Errors
    ///
    /// Returns an error when the center is not a finite affine point.
    pub fn half_turn(center: ProjectivePoint) -> Result<Self, ProjectiveError> {
        let center = affine_coordinates(center)?;
        Ok(Self::similarity(
            ComplexCoordinate::new(-1.0, 0.0),
            ComplexCoordinate::new(0.0, 0.0),
            (
                ComplexCoordinate::new(2.0, 0.0) * center.0,
                ComplexCoordinate::new(2.0, 0.0) * center.1,
            ),
        ))
    }

    /// Translation from one finite affine point to another.
    ///
    /// # Errors
    ///
    /// Returns an error when either point is not finite affine.
    pub fn translation(
        from: ProjectivePoint,
        to: ProjectivePoint,
    ) -> Result<Self, ProjectiveError> {
        let from = affine_coordinates(from)?;
        let to = affine_coordinates(to)?;
        Ok(Self::similarity(
            ComplexCoordinate::new(1.0, 0.0),
            ComplexCoordinate::new(0.0, 0.0),
            (to.0 - from.0, to.1 - from.1),
        ))
    }

    #[allow(
        clippy::needless_range_loop,
        reason = "Row and column indices address a fixed 3x3 matrix."
    )]
    fn inverse(&self) -> Result<[[ComplexCoordinate; 3]; 3], ProjectiveError> {
        const REMAINING: [[usize; 2]; 3] = [[1, 2], [0, 2], [0, 1]];
        let determinant = determinant3(self.matrix);
        if determinant.norm() <= STANDARD_PRECISION {
            return Err(ProjectiveError::DegenerateTransform);
        }
        let zero = ComplexCoordinate::new(0.0, 0.0);
        let mut cofactors = [[zero; 3]; 3];
        for row in 0..3 {
            for column in 0..3 {
                let rows = REMAINING[row];
                let columns = REMAINING[column];
                let minor = self.matrix[rows[0]][columns[0]] * self.matrix[rows[1]][columns[1]]
                    - self.matrix[rows[0]][columns[1]] * self.matrix[rows[1]][columns[0]];
                let sign = if (row + column) % 2 == 0 { 1.0 } else { -1.0 };
                cofactors[row][column] = minor * sign;
            }
        }
        let mut inverse = [[zero; 3]; 3];
        for row in 0..3 {
            for column in 0..3 {
                inverse[row][column] = cofactors[column][row] / determinant;
            }
        }
        Ok(inverse)
    }

    #[allow(
        clippy::needless_range_loop,
        reason = "Row and column indices address a fixed 3x3 matrix."
    )]
    fn map_point(&self, point: ProjectivePoint) -> Result<ProjectivePoint, ProjectiveError> {
        let coordinates = point.coordinates();
        let mut mapped = [ComplexCoordinate::new(0.0, 0.0); 3];
        for row in 0..3 {
            for column in 0..3 {
                mapped[row] += self.matrix[row][column] * coordinates[column];
            }
        }
        ProjectivePoint::new(mapped[0], mapped[1], mapped[2])
    }

    fn map_line(&self, line: ProjectiveLine) -> Result<ProjectiveLine, ProjectiveError> {
        let inverse = self.inverse()?;
        let coefficients = line.coefficients();
        let mut mapped = [ComplexCoordinate::new(0.0, 0.0); 3];
        for row in 0..3 {
            for column in 0..3 {
                mapped[row] += inverse[column][row] * coefficients[column];
            }
        }
        ProjectiveLine::new(mapped[0], mapped[1], mapped[2])
    }

    #[allow(
        clippy::many_single_char_names,
        reason = "The coefficient names mirror the homogeneous conic equation."
    )]
    fn map_conic(
        &self,
        conic: ComplexProjectiveConic,
    ) -> Result<ComplexProjectiveConic, ProjectiveError> {
        let inverse = self.inverse()?;
        if let Some(circle) = conic.circle {
            return Ok(self.map_circle(circle));
        }
        let [a, b, c, d, e, f] = conic.coefficients;
        let half = ComplexCoordinate::new(0.5, 0.0);
        let source = [
            [a, half * b, half * d],
            [half * b, c, half * e],
            [half * d, half * e, f],
        ];
        let mut intermediate = [[ComplexCoordinate::new(0.0, 0.0); 3]; 3];
        for row in 0..3 {
            for column in 0..3 {
                for index in 0..3 {
                    intermediate[row][column] += inverse[index][row] * source[index][column];
                }
            }
        }
        let mut mapped = [[ComplexCoordinate::new(0.0, 0.0); 3]; 3];
        for row in 0..3 {
            for column in 0..3 {
                for index in 0..3 {
                    mapped[row][column] += intermediate[row][index] * inverse[index][column];
                }
            }
        }
        Ok(ComplexProjectiveConic {
            coefficients: [
                mapped[0][0],
                mapped[0][1] + mapped[1][0],
                mapped[1][1],
                mapped[0][2] + mapped[2][0],
                mapped[1][2] + mapped[2][1],
                mapped[2][2],
            ],
            circle: None,
        })
    }

    fn map_circle(&self, circle: CircleParameters) -> ComplexProjectiveConic {
        let [[a, b, tx], [c, d, ty], _] = self.matrix;
        let center_x = a * circle.center_x + b * circle.center_y + tx;
        let center_y = c * circle.center_x + d * circle.center_y + ty;
        ComplexProjectiveConic::circle(center_x, center_y, circle.radius_squared * (a * a + c * c))
    }

    fn map_affine(
        &self,
        point: crate::RealAffinePoint,
    ) -> Result<crate::RealAffinePoint, ProjectiveError> {
        real_affine_point(self.map_point(ProjectivePoint::real_affine(point.x, point.y))?)
    }

    /// Applies this transform to an evaluated object.
    ///
    /// # Errors
    ///
    /// Returns [`TransformError::UnsupportedObject`] for circular arcs,
    /// sectors, and measurements, and a projective error when the image is
    /// undefined or not real affine where the object kind requires it.
    pub fn apply(&self, object: &GeometricObject) -> Result<GeometricObject, TransformError> {
        Ok(match object {
            GeometricObject::Point(point) => GeometricObject::Point(self.map_point(*point)?),
            GeometricObject::Line(line) => GeometricObject::Line(self.map_line(*line)?),
            GeometricObject::Segment(segment) => GeometricObject::Segment(AffineSegment {
                start: self.map_affine(segment.start)?,
                end: self.map_affine(segment.end)?,
            }),
            GeometricObject::Ray(ray) => GeometricObject::Ray(AffineRay {
                origin: self.map_affine(ray.origin)?,
                through: self.map_affine(ray.through)?,
            }),
            GeometricObject::Vector(vector) => GeometricObject::Vector(AffineVector {
                start: self.map_affine(vector.start)?,
                end: self.map_affine(vector.end)?,
            }),
            GeometricObject::Conic(conic) => GeometricObject::Conic(self.map_conic(*conic)?),
            GeometricObject::FilledPolygon(polygon) => {
                let mut vertices = Vec::with_capacity(polygon.vertices().len());
                for vertex in polygon.vertices() {
                    let mapped = self.map_affine(*vertex)?;
                    vertices.push(ProjectivePoint::real_affine(mapped.x, mapped.y));
                }
                GeometricObject::FilledPolygon(FilledPolygon::new(&vertices)?)
            }
            GeometricObject::CircularArc(_)
            | GeometricObject::CircularSector(_)
            | GeometricObject::Measurement(_) => {
                return Err(TransformError::UnsupportedObject);
            }
        })
    }
}

/// Solves `[[px, -py], [py, px]] [alpha; beta] = [qx; qy]`.
fn solve_similarity(
    source: (ComplexCoordinate, ComplexCoordinate),
    target: (ComplexCoordinate, ComplexCoordinate),
) -> Result<(ComplexCoordinate, ComplexCoordinate), ProjectiveError> {
    let (px, py) = source;
    let (qx, qy) = target;
    let determinant = px * px + py * py;
    if determinant.norm() <= STANDARD_PRECISION {
        return Err(ProjectiveError::CoincidentAffinePoints);
    }
    Ok((
        (qx * px + qy * py) / determinant,
        (qy * px - qx * py) / determinant,
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn point(x: f64, y: f64) -> ProjectivePoint {
        ProjectivePoint::real_affine(x, y)
    }

    fn mapped(transform: &ComplexAffineTransform, source: ProjectivePoint) -> ProjectivePoint {
        let GeometricObject::Point(mapped) = transform
            .apply(&GeometricObject::Point(source))
            .expect("mapped")
        else {
            panic!("point");
        };
        mapped
    }

    #[test]
    fn reflection_flips_across_the_axis() {
        let transform = ComplexAffineTransform::reflection(
            ProjectiveLine::new(0.0.into(), 1.0.into(), 0.0.into()).expect("line"),
        )
        .expect("reflection");
        assert!(mapped(&transform, point(1.0, 2.0)).is_equivalent_to(point(1.0, -2.0)));
    }

    #[test]
    fn half_turn_and_translation_move_points() {
        let half = ComplexAffineTransform::half_turn(point(1.0, 0.0)).expect("half turn");
        assert!(mapped(&half, point(3.0, 2.0)).is_equivalent_to(point(-1.0, -2.0)));

        let shift =
            ComplexAffineTransform::translation(point(1.0, 1.0), point(2.0, 3.0)).expect("shift");
        assert!(mapped(&shift, point(0.0, 0.0)).is_equivalent_to(point(1.0, 2.0)));
    }

    #[test]
    fn rotation_maps_the_pair_exactly() {
        let transform = ComplexAffineTransform::from_center_pair(
            point(0.0, 0.0),
            point(1.0, 0.0),
            point(0.0, 2.0),
        )
        .expect("rotation");
        let image = mapped(&transform, point(1.0, 0.0));
        assert!(image.is_equivalent_to(point(0.0, 2.0)), "{image:?}");
        assert!(mapped(&transform, point(0.0, 1.0)).is_equivalent_to(point(-2.0, 0.0)));
    }

    #[test]
    fn two_pairs_determine_one_similarity() {
        let transform = ComplexAffineTransform::from_pairs(
            point(1.0, 0.0),
            point(0.0, 2.0),
            point(0.0, 1.0),
            point(-2.0, 0.0),
        )
        .expect("similarity");
        assert!(mapped(&transform, point(1.0, 0.0)).is_equivalent_to(point(0.0, 2.0)));
        assert!(mapped(&transform, point(0.0, 1.0)).is_equivalent_to(point(-2.0, 0.0)));
    }

    #[test]
    fn conics_and_bounded_objects_follow_the_transform() {
        let circle =
            ComplexProjectiveConic::circle_center_radius(point(2.0, 3.0), 2.0).expect("circle");
        let transform = ComplexAffineTransform::half_turn(point(0.0, 0.0)).expect("half turn");
        let GeometricObject::Conic(mapped) = transform
            .apply(&GeometricObject::Conic(circle))
            .expect("mapped")
        else {
            panic!("conic");
        };
        assert!(mapped.is_incident_with(point(-4.0, -3.0)));

        let segment = GeometricObject::Segment(AffineSegment {
            start: crate::RealAffinePoint { x: 0.0, y: 0.0 },
            end: crate::RealAffinePoint { x: 1.0, y: 0.0 },
        });
        let GeometricObject::Segment(mapped) = transform.apply(&segment).expect("mapped") else {
            panic!("segment");
        };
        assert_eq!(mapped.start, crate::RealAffinePoint { x: 0.0, y: 0.0 });
        assert_eq!(mapped.end, crate::RealAffinePoint { x: -1.0, y: 0.0 });
    }

    #[test]
    fn translated_circle_retains_its_radius_and_local_incidence() {
        let circle =
            ComplexProjectiveConic::circle_center_radius(point(0.0, 0.0), 2.0).expect("circle");
        let shift = ComplexAffineTransform::translation(point(0.0, 0.0), point(1e9, 0.0))
            .expect("translation");
        let GeometricObject::Conic(image) = shift
            .apply(&GeometricObject::Conic(circle))
            .expect("transformed circle")
        else {
            panic!("conic");
        };
        assert!(image.is_incident_with(point(1e9 + 2.0, 0.0)));
        assert!(!image.is_incident_with(point(1e9, 0.0)));
        let crate::ConicRenderability::Renderable(crate::AffineConic::Circle(rendered)) =
            image.renderability()
        else {
            panic!("expected real circle");
        };
        assert!((rendered.center.x - 1e9).abs() < 1e-6);
        assert!((rendered.radius - 2.0).abs() < 1e-8);
        let center = image.center().expect("center").coordinates();
        assert!(((center[0] / center[2]).re - 1e9).abs() < 1e-6);
        let at_zero = image
            .point_at_locus_parameter(crate::LocusParameter::real(0.0))
            .expect("point");
        assert!(image.is_incident_with(at_zero));
    }

    #[test]
    fn reflection_preserves_distant_complex_circle_incidence() {
        let center = ComplexCoordinate::new(1e9, 1.0);
        let circle = ComplexProjectiveConic::circle(center, 0.0.into(), 4.0.into());
        let axis = ProjectiveLine::new(1.0.into(), 0.0.into(), 0.0.into()).expect("axis");
        let reflection = ComplexAffineTransform::reflection(axis).expect("reflection");
        let GeometricObject::Conic(image) = reflection
            .apply(&GeometricObject::Conic(circle))
            .expect("image")
        else {
            panic!("conic");
        };
        let source =
            ProjectivePoint::new(center + 2.0, 0.0.into(), 1.0.into()).expect("complex point");
        assert!(circle.is_incident_with(source));
        assert!(image.is_incident_with(mapped(&reflection, source)));
        assert_eq!(image.renderability(), crate::ConicRenderability::NonReal);
        for imaginary in [-1.0, 1.0] {
            let infinity = ProjectivePoint::new(
                1.0.into(),
                ComplexCoordinate::new(0.0, imaginary),
                0.0.into(),
            )
            .expect("circular point");
            assert!(image.is_incident_with(infinity));
        }
    }

    #[test]
    fn reflection_uses_the_axis_geometry() {
        // Axis y = x.
        let axis = ProjectiveLine::new(1.0.into(), (-1.0).into(), 0.0.into()).expect("line");
        let transform = ComplexAffineTransform::reflection(axis).expect("reflection");
        let image = mapped(&transform, point(1.0, 0.0));
        assert!(image.is_equivalent_to(point(0.0, 1.0)), "{image:?}");
        assert!(mapped(&transform, point(2.0, 2.0)).is_equivalent_to(point(2.0, 2.0)));
    }

    #[test]
    fn reflection_maps_a_line_across_a_horizontal_axis() {
        let axis = ProjectiveLine::new(0.0.into(), 1.0.into(), (-1.0).into()).expect("axis");
        let source = ProjectiveLine::new(0.0.into(), 1.0.into(), (-2.0).into()).expect("line");
        let transform = ComplexAffineTransform::reflection(axis).expect("reflection");
        let GeometricObject::Line(image) = transform
            .apply(&GeometricObject::Line(source))
            .expect("line image")
        else {
            panic!("line");
        };
        let expected = ProjectiveLine::new(0.0.into(), 1.0.into(), 0.0.into()).expect("line");
        assert!(image.is_equivalent_to(expected), "{image:?}");
    }

    #[test]
    fn reflection_maps_a_line_across_a_slanted_non_origin_axis() {
        // Axis y = x + 1; source y = 2 becomes x = 1.
        let axis = ProjectiveLine::new((-1.0).into(), 1.0.into(), (-1.0).into()).expect("axis");
        let source = ProjectiveLine::new(0.0.into(), 1.0.into(), (-2.0).into()).expect("line");
        let transform = ComplexAffineTransform::reflection(axis).expect("reflection");
        let GeometricObject::Line(image) = transform
            .apply(&GeometricObject::Line(source))
            .expect("line image")
        else {
            panic!("line");
        };
        let expected = ProjectiveLine::new(1.0.into(), 0.0.into(), (-1.0).into()).expect("line");
        assert!(image.is_equivalent_to(expected), "{image:?}");
    }

    #[test]
    fn reflection_maps_a_line_across_a_vertical_non_origin_axis() {
        let axis = ProjectiveLine::new(1.0.into(), 0.0.into(), (-2.0).into()).expect("axis");
        let source = ProjectiveLine::new(1.0.into(), 0.0.into(), 0.0.into()).expect("line");
        let transform = ComplexAffineTransform::reflection(axis).expect("reflection");
        let GeometricObject::Line(image) = transform
            .apply(&GeometricObject::Line(source))
            .expect("line image")
        else {
            panic!("line");
        };
        let expected = ProjectiveLine::new(1.0.into(), 0.0.into(), (-4.0).into()).expect("line");
        assert!(image.is_equivalent_to(expected), "{image:?}");
    }

    #[test]
    fn similarity_centers_need_not_be_the_origin() {
        let rotated = ComplexAffineTransform::from_center_pair(
            point(1.0, 1.0),
            point(2.0, 1.0),
            point(1.0, 2.0),
        )
        .expect("rotation");
        assert!(mapped(&rotated, point(3.0, 1.0)).is_equivalent_to(point(1.0, 3.0)));

        let dilated =
            ComplexAffineTransform::dilate(point(1.0, 1.0), point(2.0, 1.0), point(1.0, 3.0))
                .expect("dilation");
        assert!(mapped(&dilated, point(3.0, 1.0)).is_equivalent_to(point(5.0, 1.0)));
    }

    #[test]
    fn lines_keep_incidence_with_mapped_points() {
        let transform = ComplexAffineTransform::half_turn(point(1.0, 0.0)).expect("half turn");
        let first = point(2.0, 0.0);
        let second = point(3.0, 1.0);
        let line = crate::projective::line_through(first, second).expect("line");
        let GeometricObject::Line(image) = transform
            .apply(&GeometricObject::Line(line))
            .expect("line image")
        else {
            panic!("line");
        };
        assert!(image.is_incident_with(mapped(&transform, first)));
        assert!(image.is_incident_with(mapped(&transform, second)));
    }

    #[test]
    fn conic_images_contain_mapped_points() {
        let conic =
            ComplexProjectiveConic::circle_center_radius(point(2.0, 3.0), 2.0).expect("circle");
        let transform = ComplexAffineTransform::half_turn(point(0.0, 0.0)).expect("half turn");
        let GeometricObject::Conic(image) = transform
            .apply(&GeometricObject::Conic(conic))
            .expect("conic image")
        else {
            panic!("conic");
        };
        for angle in [0.0_f64, 0.7, 2.4, 5.1] {
            let source = point(2.0 + 2.0 * angle.cos(), 3.0 + 2.0 * angle.sin());
            assert!(conic.is_incident_with(source));
            assert!(image.is_incident_with(mapped(&transform, source)));
        }
    }

    #[test]
    fn measurements_are_not_transformable() {
        assert_eq!(
            ComplexAffineTransform::half_turn(point(0.0, 0.0))
                .expect("half turn")
                .apply(&GeometricObject::Measurement(1.0)),
            Err(TransformError::UnsupportedObject),
        );
    }
}
