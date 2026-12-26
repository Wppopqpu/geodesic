use num_complex::Complex64;

use crate::ProjectiveError;

/// Initial tolerance aligned with `GeoGebra`'s standard comparison precision.
pub const STANDARD_PRECISION: f64 = 1e-8;

/// `f32` projection of [`STANDARD_PRECISION`] for renderer adapters.
pub const STANDARD_PRECISION_F32: f32 = 1e-8;

/// Upper boundary of the conservative reality-classification ambiguity band.
pub(crate) const REALITY_AMBIGUITY_LIMIT: f64 = 1e-5;

/// A complex coordinate used by homogeneous projective values.
pub type ComplexCoordinate = Complex64;

/// A valid point in the complex projective plane.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ProjectivePoint {
    coordinates: [ComplexCoordinate; 3],
}

/// A valid line in the complex projective plane.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ProjectiveLine {
    coefficients: [ComplexCoordinate; 3],
}

/// Borrowed homogeneous coordinates shared by primal points and dual lines.
///
/// The coordinate array remains owned by the geometric value. Consumers that
/// only need projective matching can borrow it without constructing a
/// temporary [`ProjectivePoint`].
pub(crate) trait ProjectiveCoordinates {
    fn coordinates_ref(&self) -> &[ComplexCoordinate; 3];
}

impl ProjectiveCoordinates for ProjectivePoint {
    fn coordinates_ref(&self) -> &[ComplexCoordinate; 3] {
        &self.coordinates
    }
}

impl ProjectiveCoordinates for ProjectiveLine {
    fn coordinates_ref(&self) -> &[ComplexCoordinate; 3] {
        &self.coefficients
    }
}

/// A point that can be drawn in the initial real affine canvas.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct RealAffinePoint {
    /// Horizontal affine coordinate.
    pub x: f64,
    /// Vertical affine coordinate.
    pub y: f64,
}

impl RealAffinePoint {
    /// Returns the Euclidean distance to another affine point.
    #[must_use]
    pub fn distance_to(self, other: Self) -> f64 {
        (self.x - other.x).hypot(self.y - other.y)
    }

    /// Converts this value to a finite projective point.
    #[must_use]
    pub fn projective(self) -> ProjectivePoint {
        ProjectivePoint::real_affine(self.x, self.y)
    }
}

/// Real line coefficients with a unit-length affine normal.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct RealAffineLine {
    /// Horizontal normal component.
    pub a: f64,
    /// Vertical normal component.
    pub b: f64,
    /// Constant term in `a*x + b*y + c = 0`.
    pub c: f64,
}

/// Display classification under the kernel's normalized tolerance policy.
///
/// This is a floating-point policy, not a certified interval error bound.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Renderability<T = RealAffinePoint> {
    /// The object has a supported real affine representation.
    Renderable(T),
    /// The object is real and lies entirely at infinity in the chart.
    AtInfinity,
    /// At least one phase-normalized homogeneous component is non-real.
    NonReal,
    /// Reality is ambiguous, input is non-finite, or affine extraction is ill-conditioned.
    NumericallyUncertain,
}

impl ProjectivePoint {
    /// Builds a point from non-zero homogeneous complex coordinates.
    ///
    /// # Errors
    ///
    /// Returns [`ProjectiveError::ZeroCoordinates`] for an all-zero tuple, or
    /// [`ProjectiveError::NonFiniteCoordinates`] for non-finite components.
    pub fn new(
        x: ComplexCoordinate,
        y: ComplexCoordinate,
        z: ComplexCoordinate,
    ) -> Result<Self, ProjectiveError> {
        let coordinates = [x, y, z];
        normalized(coordinates)?;
        Ok(Self { coordinates })
    }

    /// Builds a finite real-affine point.
    #[must_use]
    pub fn real_affine(x: f64, y: f64) -> Self {
        Self {
            coordinates: [
                ComplexCoordinate::new(x, 0.0),
                ComplexCoordinate::new(y, 0.0),
                ComplexCoordinate::new(1.0, 0.0),
            ],
        }
    }

    /// Returns the homogeneous coordinates exactly as stored.
    #[must_use]
    pub fn coordinates(&self) -> [ComplexCoordinate; 3] {
        self.coordinates
    }

    /// Returns whether two points represent the same projective point within
    /// [`STANDARD_PRECISION`]. Finite points are compared in affine
    /// coordinates with an additional floating-point rounding allowance.
    /// If affine division is non-finite, normalized homogeneous coordinates
    /// are compared using relative and subnormal rounding allowances.
    #[must_use]
    pub fn is_equivalent_to(self, other: Self) -> bool {
        Self::equivalent_coordinates(&self.coordinates, &other.coordinates)
    }

    /// Returns whether two borrowed homogeneous coordinate arrays represent
    /// the same projective value within [`STANDARD_PRECISION`].
    pub(crate) fn equivalent_coordinates(
        first: &[ComplexCoordinate; 3],
        second: &[ComplexCoordinate; 3],
    ) -> bool {
        let (Ok(left), Ok(right)) = (normalized(*first), normalized(*second)) else {
            return false;
        };
        let (left_infinite, right_infinite) = (first[2].norm() == 0.0, second[2].norm() == 0.0);
        if left_infinite != right_infinite {
            return false;
        }
        if left_infinite {
            // A normalized point's pivot can switch between x and y, changing
            // its phase even though the point at infinity is unchanged.
            return (left[0] * right[1] - left[1] * right[0]).norm() <= STANDARD_PRECISION;
        }
        if left[2].norm() == 0.0 || right[2].norm() == 0.0 {
            return bounded_homogeneous_equivalence(*first, *second, left, right);
        }
        // Homogeneous error can hide a large separation in affine space.
        let left_affine = [left[0] / left[2], left[1] / left[2]];
        let right_affine = [right[0] / right[2], right[1] / right[2]];
        if left_affine
            .iter()
            .chain(&right_affine)
            .any(|value| !value.re.is_finite() || !value.im.is_finite())
        {
            return bounded_homogeneous_equivalence(*first, *second, left, right);
        }
        left_affine.iter().zip(right_affine).all(|(left, right)| {
            let scale = left.norm().max(right.norm()).max(1.0);
            scale.is_finite()
                && (*left - right).norm() <= STANDARD_PRECISION + 16.0 * f64::EPSILON * scale
        })
    }

    /// Builds a point from unchecked homogeneous coordinates for tests that
    /// exercise invalid-value handling.
    #[cfg(test)]
    pub(crate) fn from_raw_coordinates(coordinates: [ComplexCoordinate; 3]) -> Self {
        Self { coordinates }
    }

    /// Returns phase-normalized homogeneous coordinates when they are finite.
    /// Returns phase-normalized homogeneous coordinates when they are finite.
    ///
    /// The largest homogeneous component fixes both scale and phase, making
    /// equivalent projective values deterministic at persistence boundaries.
    #[must_use]
    pub fn normalized_coordinates(self) -> Option<[ComplexCoordinate; 3]> {
        normalized(self.coordinates).ok()
    }

    /// Builds one of the circular points at infinity `(1 : ±i : 0)`.
    pub(crate) fn circular_point(imaginary: f64) -> Self {
        Self {
            coordinates: [
                ComplexCoordinate::new(1.0, 0.0),
                ComplexCoordinate::new(0.0, imaginary),
                ComplexCoordinate::new(0.0, 0.0),
            ],
        }
    }

    /// Classifies whether the point can be drawn in the initial canvas chart.
    #[must_use]
    pub fn renderability(&self) -> Renderability {
        let Ok(normalized_coordinates) = normalized(self.coordinates) else {
            return Renderability::NumericallyUncertain;
        };
        match real_components(self.coordinates) {
            Renderability::Renderable([x, y, z]) => {
                if normalized_coordinates[2].norm() == 0.0 {
                    Renderability::AtInfinity
                } else if z.abs() <= STANDARD_PRECISION {
                    Renderability::NumericallyUncertain
                } else {
                    // Division can magnify an otherwise negligible imaginary residual.
                    let [cx, cy, cz] = normalized_coordinates;
                    if (cx / cz).im.abs().max((cy / cz).im.abs()) > STANDARD_PRECISION {
                        return Renderability::NumericallyUncertain;
                    }
                    Renderability::Renderable(RealAffinePoint { x: x / z, y: y / z })
                }
            }
            Renderability::NonReal => Renderability::NonReal,
            Renderability::AtInfinity => Renderability::AtInfinity,
            Renderability::NumericallyUncertain => Renderability::NumericallyUncertain,
        }
    }
}

fn bounded_homogeneous_equivalence(
    left: [ComplexCoordinate; 3],
    right: [ComplexCoordinate; 3],
    left_normalized: [ComplexCoordinate; 3],
    right_normalized: [ComplexCoordinate; 3],
) -> bool {
    let pivot = (0..3).max_by(|&a, &b| {
        left_normalized[a]
            .norm()
            .min(right_normalized[a].norm())
            .total_cmp(&left_normalized[b].norm().min(right_normalized[b].norm()))
    });
    let Some(pivot) = pivot else {
        return false;
    };
    let pivot_scale = component_scale(left[pivot], right[pivot]);
    if pivot_scale == 0.0 {
        return false;
    }
    let left_pivot = left[pivot] / pivot_scale;
    let right_pivot = right[pivot] / pivot_scale;
    if left_pivot.norm() < f64::MIN_POSITIVE || right_pivot.norm() < f64::MIN_POSITIVE {
        return false;
    }
    (0..3).all(|index| {
        let scale = component_scale(left[index], right[index]);
        if scale == 0.0 {
            return true;
        }
        let first = (left[index] / scale) * right_pivot;
        let second = (right[index] / scale) * left_pivot;
        let rounding = (f64::from_bits(32) / scale).min(0.001);
        let tolerance = (32.0 * f64::EPSILON + rounding) * first.norm().max(second.norm());
        (first - second).norm() <= tolerance
    })
}

fn component_scale(left: ComplexCoordinate, right: ComplexCoordinate) -> f64 {
    left.re
        .abs()
        .max(left.im.abs())
        .max(right.re.abs())
        .max(right.im.abs())
}

/// Extracts a real finite affine point for a bounded construction.
///
/// The original complex projective value remains unchanged.
///
/// # Errors
///
/// Returns [`ProjectiveError::NonRealAffinePoint`] if the point is non-real,
/// at infinity, or numerically uncertain in the initial real affine chart.
pub fn real_affine_point(point: ProjectivePoint) -> Result<RealAffinePoint, ProjectiveError> {
    match point.renderability() {
        Renderability::Renderable(point) => Ok(point),
        Renderability::AtInfinity
        | Renderability::NonReal
        | Renderability::NumericallyUncertain => Err(ProjectiveError::NonRealAffinePoint),
    }
}

impl ProjectiveLine {
    /// Builds a line from non-zero homogeneous coefficients `a*x + b*y + c*z = 0`.
    ///
    /// # Errors
    ///
    /// Returns [`ProjectiveError::ZeroCoordinates`] for an all-zero tuple, or
    /// [`ProjectiveError::NonFiniteCoordinates`] for non-finite components.
    pub fn new(
        a: ComplexCoordinate,
        b: ComplexCoordinate,
        c: ComplexCoordinate,
    ) -> Result<Self, ProjectiveError> {
        let coefficients = [a, b, c];
        normalized(coefficients)?;
        Ok(Self { coefficients })
    }

    /// Returns the homogeneous line coefficients exactly as stored.
    #[must_use]
    pub fn coefficients(&self) -> [ComplexCoordinate; 3] {
        self.coefficients
    }

    /// Returns whether two lines represent the same projective line within
    /// [`STANDARD_PRECISION`].
    #[must_use]
    pub fn is_equivalent_to(self, other: Self) -> bool {
        let (Ok(left), Ok(right)) = (
            normalized(self.coefficients),
            normalized(other.coefficients),
        ) else {
            return false;
        };
        [
            left[0] * right[1] - left[1] * right[0],
            left[0] * right[2] - left[2] * right[0],
            left[1] * right[2] - left[2] * right[1],
        ]
        .into_iter()
        .all(|value| value.norm() <= STANDARD_PRECISION)
    }

    /// Extracts a real affine line after removing homogeneous scale and phase.
    ///
    /// Non-real lines may contain isolated real points; this method classifies
    /// whether the entire line has a supported real affine representation.
    #[must_use]
    pub fn renderability(&self) -> Renderability<RealAffineLine> {
        let Ok(values) = normalized(self.coefficients) else {
            return Renderability::NumericallyUncertain;
        };
        match real_components(self.coefficients) {
            Renderability::Renderable([a, b, c]) => {
                let length = a.hypot(b);
                if values[0].norm() == 0.0 && values[1].norm() == 0.0 {
                    Renderability::AtInfinity
                } else if length <= STANDARD_PRECISION {
                    Renderability::NumericallyUncertain
                } else {
                    Renderability::Renderable(RealAffineLine {
                        a: a / length,
                        b: b / length,
                        c: c / length,
                    })
                }
            }
            Renderability::NonReal => Renderability::NonReal,
            Renderability::AtInfinity => Renderability::AtInfinity,
            Renderability::NumericallyUncertain => Renderability::NumericallyUncertain,
        }
    }

    /// Returns the signed-distance parameter of an affine point along this line.
    ///
    /// The parameter follows the stored homogeneous representative's
    /// orientation: the affine direction is scaled to unit length by a
    /// positive factor only, so it stays continuous while the stored
    /// coefficients vary continuously. Returns `None` for a non-real line or
    /// one without an affine direction.
    #[must_use]
    pub fn affine_parameter(&self, point: RealAffinePoint) -> Option<f64> {
        let [a, b, _] = self.oriented_real_coefficients()?;
        let length = a.hypot(b);
        (length > STANDARD_PRECISION).then(|| (b * point.x - a * point.y) / length)
    }

    /// Evaluates a possibly complex parameter on this real affine line.
    ///
    /// # Errors
    ///
    /// Returns [`ProjectiveError::NonRealAffineLine`] when the line has no
    /// stable real affine direction.
    pub(crate) fn affine_point_at(
        &self,
        parameter: ComplexCoordinate,
    ) -> Result<ProjectivePoint, ProjectiveError> {
        let [a, b, c] = self
            .oriented_real_coefficients()
            .ok_or(ProjectiveError::NonRealAffineLine)?;
        let length = a.hypot(b);
        if length <= STANDARD_PRECISION {
            return Err(ProjectiveError::NonRealAffineLine);
        }
        let (a, b, c) = (a / length, b / length, c / length);
        ProjectivePoint::new(
            ComplexCoordinate::new(-a * c, 0.0) + b * parameter,
            ComplexCoordinate::new(-b * c, 0.0) - a * parameter,
            ComplexCoordinate::new(1.0, 0.0),
        )
    }

    /// Extracts real coefficients oriented like the stored representative.
    fn oriented_real_coefficients(&self) -> Option<[f64; 3]> {
        let values = normalized_oriented(self.coefficients).ok()?;
        let residual = values
            .iter()
            .map(|value| value.im.abs())
            .fold(0.0_f64, f64::max);
        (residual <= STANDARD_PRECISION).then(|| values.map(|value| value.re))
    }

    /// Returns whether this line is incident with a point under the standard tolerance.
    #[must_use]
    pub fn is_incident_with(&self, point: ProjectivePoint) -> bool {
        let Ok([coefficient_x, coefficient_y, coefficient_z]) = normalized(self.coefficients)
        else {
            return false;
        };
        let Ok([coordinate_x, coordinate_y, coordinate_z]) = normalized(point.coordinates) else {
            return false;
        };
        is_near_zero(
            coefficient_x * coordinate_x
                + coefficient_y * coordinate_y
                + coefficient_z * coordinate_z,
        )
    }

    /// Returns the projective intersection with another line.
    ///
    /// # Errors
    ///
    /// Returns [`ProjectiveError::NonUniqueIntersection`] when the lines are
    /// coincident under [`STANDARD_PRECISION`].
    pub fn intersection(self, other: Self) -> Result<ProjectivePoint, ProjectiveError> {
        let coordinates = projective_cross_product(self.coefficients, other.coefficients)?;
        ProjectivePoint::new(coordinates[0], coordinates[1], coordinates[2])
            .map_err(|_| ProjectiveError::NonUniqueIntersection)
    }

    /// Returns the point at infinity of this line's direction.
    ///
    /// For `a*x + b*y + c*z = 0` the direction is `(b : -a : 0)`.
    ///
    /// # Errors
    ///
    /// Returns [`ProjectiveError::UndefinedInfinityPoint`] when `a` and `b`
    /// both vanish, which is the line at infinity.
    pub fn point_at_infinity(self) -> Result<ProjectivePoint, ProjectiveError> {
        let [a, b, _] = self.coefficients;
        ProjectivePoint::new(b, -a, ComplexCoordinate::new(0.0, 0.0))
            .map_err(|_| ProjectiveError::UndefinedInfinityPoint)
    }

    /// Builds the line at infinity `z = 0`.
    pub(crate) fn line_at_infinity() -> Self {
        Self {
            coefficients: [
                ComplexCoordinate::new(0.0, 0.0),
                ComplexCoordinate::new(0.0, 0.0),
                ComplexCoordinate::new(1.0, 0.0),
            ],
        }
    }
}

/// Returns the line passing through two distinct projective points.
///
/// # Errors
///
/// Returns [`ProjectiveError::NonUniqueIntersection`] when the points are
/// projectively equal under [`STANDARD_PRECISION`].
pub fn line_through(
    first: ProjectivePoint,
    second: ProjectivePoint,
) -> Result<ProjectiveLine, ProjectiveError> {
    let coefficients = projective_cross_product(first.coordinates, second.coordinates)?;
    ProjectiveLine::new(coefficients[0], coefficients[1], coefficients[2])
        .map_err(|_| ProjectiveError::NonUniqueIntersection)
}

/// Returns the line parallel to `line` and incident with `point`.
///
/// # Errors
///
/// Returns [`ProjectiveError::NonUniqueIntersection`] when `line` is the line
/// at infinity and no finite affine parallel is defined.
pub fn parallel_through(
    point: ProjectivePoint,
    line: ProjectiveLine,
) -> Result<ProjectiveLine, ProjectiveError> {
    let [coordinate_x, coordinate_y, coordinate_z] = normalized(point.coordinates)?;
    let [coefficient_x, coefficient_y, _] = normalized_oriented(line.coefficients)?;
    ProjectiveLine::new(
        coefficient_x * coordinate_z,
        coefficient_y * coordinate_z,
        -(coefficient_x * coordinate_x + coefficient_y * coordinate_y),
    )
    .map_err(|_| ProjectiveError::NonUniqueIntersection)
}

/// Returns the Euclidean-affine perpendicular to `line` through `point`.
///
/// # Errors
///
/// Returns [`ProjectiveError::NonUniqueIntersection`] when `line` is the line
/// at infinity and no finite affine perpendicular is defined.
pub fn perpendicular_through(
    point: ProjectivePoint,
    line: ProjectiveLine,
) -> Result<ProjectiveLine, ProjectiveError> {
    let [coordinate_x, coordinate_y, coordinate_z] = normalized(point.coordinates)?;
    let [coefficient_x, coefficient_y, _] = normalized_oriented(line.coefficients)?;
    ProjectiveLine::new(
        coefficient_y * coordinate_z,
        -coefficient_x * coordinate_z,
        -coefficient_y * coordinate_x + coefficient_x * coordinate_y,
    )
    .map_err(|_| ProjectiveError::NonUniqueIntersection)
}

/// Returns the orthogonal projection of `point` onto `line`.
///
/// The result is the intersection of `line` with the Euclidean-affine
/// perpendicular through `point`, computed directly in homogeneous
/// coordinates. Callers passing a bounded track give its supporting line, so a
/// foot on a segment or ray may lie outside the track, matching how
/// intersections classify points outside a bounded locus.
///
/// # Errors
///
/// Returns [`ProjectiveError::UndefinedInfinityPoint`] when `line` is the line
/// at infinity and no finite projection exists.
#[allow(
    clippy::many_single_char_names,
    reason = "The coordinate names mirror the homogeneous point and line equations."
)]
pub fn perpendicular_foot(
    point: ProjectivePoint,
    line: ProjectiveLine,
) -> Result<ProjectivePoint, ProjectiveError> {
    let [x, y, z] = normalized(point.coordinates)?;
    let [a, b, c] = normalized_oriented(line.coefficients)?;
    ProjectivePoint::new(
        b * b * x - a * b * y - a * c * z,
        a * a * y - a * b * x - b * c * z,
        (a * a + b * b) * z,
    )
    .map_err(|_| ProjectiveError::UndefinedInfinityPoint)
}

/// Returns the midpoint between two distinct real finite points.
///
/// # Errors
///
/// Returns [`ProjectiveError::NonRealAffinePoint`] or
/// [`ProjectiveError::CoincidentAffinePoints`] when no bounded midpoint exists.
pub fn midpoint(
    first: ProjectivePoint,
    second: ProjectivePoint,
) -> Result<ProjectivePoint, ProjectiveError> {
    let first = real_affine_point(first)?;
    let second = real_affine_point(second)?;
    require_distinct_affine_points(first, second)?;
    Ok(ProjectivePoint::real_affine(
        first.x.midpoint(second.x),
        first.y.midpoint(second.y),
    ))
}

/// Returns the homogeneous barycentric combination `u*A + v*B + w*C`.
///
/// Each vertex is converted to its finite real affine representative
/// `(x, y, 1)`, so a vertex at infinity has no barycentric representative and
/// makes the construction undefined. The weights are homogeneous barycentric
/// coordinates and need not sum to one: a zero weight sum is still a valid
/// homogeneous point (a point at infinity), and the result is never divided.
/// Collinear vertices are allowed; the result is simply the weighted
/// combination.
///
/// # Errors
///
/// Returns [`ProjectiveError::NonRealAffinePoint`] when a vertex is not a real
/// finite affine point, and [`ProjectiveError::ZeroCoordinates`] or
/// [`ProjectiveError::NonFiniteCoordinates`] when the combination is all zero
/// or not finite.
pub fn triangle_center(
    first: ProjectivePoint,
    second: ProjectivePoint,
    third: ProjectivePoint,
    weights: [f64; 3],
) -> Result<ProjectivePoint, ProjectiveError> {
    let first = real_affine_point(first)?;
    let second = real_affine_point(second)?;
    let third = real_affine_point(third)?;
    let [u, v, w] = weights;
    ProjectivePoint::new(
        (u * first.x + v * second.x + w * third.x).into(),
        (u * first.y + v * second.y + w * third.y).into(),
        (u + v + w).into(),
    )
}

/// Returns the real-affine perpendicular bisector of two distinct points.
///
/// # Errors
///
/// Returns [`ProjectiveError::NonRealAffinePoint`] or
/// [`ProjectiveError::CoincidentAffinePoints`] when the construction is undefined.
pub fn perpendicular_bisector(
    first: ProjectivePoint,
    second: ProjectivePoint,
) -> Result<ProjectiveLine, ProjectiveError> {
    let first = real_affine_point(first)?;
    let second = real_affine_point(second)?;
    require_distinct_affine_points(first, second)?;
    let midpoint = RealAffinePoint {
        x: first.x.midpoint(second.x),
        y: first.y.midpoint(second.y),
    };
    let a = second.x - first.x;
    let b = second.y - first.y;
    ProjectiveLine::new(
        a.into(),
        b.into(),
        (-(a * midpoint.x + b * midpoint.y)).into(),
    )
}

/// Returns the internal angle bisector of `first`-`vertex`-`second`.
///
/// # Errors
///
/// Returns [`ProjectiveError::DegenerateAffineAngle`] for a zero or straight
/// angle, or [`ProjectiveError::NonRealAffinePoint`] outside the real chart.
pub fn angle_bisector(
    first: ProjectivePoint,
    vertex: ProjectivePoint,
    second: ProjectivePoint,
) -> Result<ProjectiveLine, ProjectiveError> {
    let first = real_affine_point(first)?;
    let vertex = real_affine_point(vertex)?;
    let second = real_affine_point(second)?;
    let first_length = first.distance_to(vertex);
    let second_length = second.distance_to(vertex);
    if first_length <= STANDARD_PRECISION || second_length <= STANDARD_PRECISION {
        return Err(ProjectiveError::DegenerateAffineAngle);
    }
    let direction_x = (first.x - vertex.x) / first_length + (second.x - vertex.x) / second_length;
    let direction_y = (first.y - vertex.y) / first_length + (second.y - vertex.y) / second_length;
    if direction_x.hypot(direction_y) <= STANDARD_PRECISION {
        return Err(ProjectiveError::DegenerateAffineAngle);
    }
    let normal_x = -direction_y;
    let normal_y = direction_x;
    ProjectiveLine::new(
        normal_x.into(),
        normal_y.into(),
        (-(normal_x * vertex.x + normal_y * vertex.y)).into(),
    )
}

/// Returns one of the two Euclidean angle bisectors of two real affine lines.
///
/// `branch` selects the sum (`false`) or difference (`true`) of normalized
/// signed distances. Parallel lines may yield the projective line at infinity
/// for one branch, which remains a valid algebraic object but is not rendered.
///
/// # Errors
///
/// Returns [`ProjectiveError::NonRealAffineLine`] when either supporting line
/// has no stable real-affine representation.
pub fn line_angle_bisector(
    first: ProjectiveLine,
    second: ProjectiveLine,
    branch: bool,
) -> Result<ProjectiveLine, ProjectiveError> {
    let first = unit_oriented_line(first)?;
    let second = unit_oriented_line(second)?;
    let sign = if branch { -1.0 } else { 1.0 };
    ProjectiveLine::new(
        (first[0] + sign * second[0]).into(),
        (first[1] + sign * second[1]).into(),
        (first[2] + sign * second[2]).into(),
    )
}

// Unit real coefficients oriented like the stored representative, so the
// bisector stays continuous while its input lines move continuously.
fn unit_oriented_line(line: ProjectiveLine) -> Result<[f64; 3], ProjectiveError> {
    let [a, b, c] = line
        .oriented_real_coefficients()
        .ok_or(ProjectiveError::NonRealAffineLine)?;
    let length = a.hypot(b);
    if length <= STANDARD_PRECISION {
        return Err(ProjectiveError::NonRealAffineLine);
    }
    Ok([a / length, b / length, c / length])
}

fn require_distinct_affine_points(
    first: RealAffinePoint,
    second: RealAffinePoint,
) -> Result<(), ProjectiveError> {
    (first.distance_to(second) > STANDARD_PRECISION)
        .then_some(())
        .ok_or(ProjectiveError::CoincidentAffinePoints)
}

fn cross_product(
    first: [ComplexCoordinate; 3],
    second: [ComplexCoordinate; 3],
) -> [ComplexCoordinate; 3] {
    [
        first[1] * second[2] - first[2] * second[1],
        first[2] * second[0] - first[0] * second[2],
        first[0] * second[1] - first[1] * second[0],
    ]
}

// Divide by a real component scale before complex division to avoid overflow
// and underflow in the complex denominator. The largest pivot fixes phase.
pub(crate) fn normalized(
    values: [ComplexCoordinate; 3],
) -> Result<[ComplexCoordinate; 3], ProjectiveError> {
    if values
        .iter()
        .any(|value| !value.re.is_finite() || !value.im.is_finite())
    {
        return Err(ProjectiveError::NonFiniteCoordinates);
    }
    let scale = values.iter().fold(0.0_f64, |scale, value| {
        scale.max(value.re.abs()).max(value.im.abs())
    });
    if scale == 0.0 {
        return Err(ProjectiveError::ZeroCoordinates);
    }
    let scaled = values.map(|value| value / scale);
    let pivot = scaled
        .iter()
        .copied()
        .reduce(|a, b| if a.norm_sqr() >= b.norm_sqr() { a } else { b })
        .ok_or(ProjectiveError::ZeroCoordinates)?;
    Ok(scaled.map(|value| value / pivot))
}

/// Orders projective points for canonical intersection branch numbering.
///
/// Real points come first, then finite complex points, then points that cannot
/// be normalized. Within each group the order is lexicographic on
/// phase-normalized coordinates.
pub(crate) fn compare_points(
    left: &ProjectivePoint,
    right: &ProjectivePoint,
) -> std::cmp::Ordering {
    let key = |point: ProjectivePoint| {
        let coordinates = point
            .normalized_coordinates()
            .unwrap_or_else(|| point.coordinates());
        coordinates.map(|value| [value.re, value.im]).concat()
    };
    let rank = |point: ProjectivePoint| match point.normalized_coordinates() {
        Some(coordinates)
            if coordinates
                .iter()
                .all(|value| value.im.abs() <= STANDARD_PRECISION) =>
        {
            0
        }
        Some(_) => 1,
        None => 2,
    };
    rank(*left).cmp(&rank(*right)).then_with(|| {
        let left = key(*left);
        let right = key(*right);
        left.iter()
            .zip(&right)
            .map(|(left, right)| left.total_cmp(right))
            .find(|ordering| *ordering != std::cmp::Ordering::Equal)
            .unwrap_or(std::cmp::Ordering::Equal)
    })
}

/// Orders finite real, infinite real, finite non-real, and infinite non-real points.
pub(crate) fn compare_points_by_category(
    left: &ProjectivePoint,
    right: &ProjectivePoint,
) -> std::cmp::Ordering {
    let rank = |point: ProjectivePoint| {
        let Some(coordinates) = point.normalized_coordinates() else {
            return 4;
        };
        let infinite = coordinates[2].norm() == 0.0;
        let real = if infinite {
            coordinates
                .iter()
                .all(|value| value.im.abs() <= STANDARD_PRECISION)
        } else {
            (0..2).all(|index| {
                let value = coordinates[index] / coordinates[2];
                value.re.is_finite()
                    && value.im.is_finite()
                    && value.im.abs()
                        <= STANDARD_PRECISION + 16.0 * f64::EPSILON * value.re.abs().max(1.0)
            })
        };
        match (real, infinite) {
            (true, false) => 0,
            (true, true) => 1,
            (false, false) => 2,
            (false, true) => 3,
        }
    };
    rank(*left)
        .cmp(&rank(*right))
        .then_with(|| compare_points(left, right))
}

// Keep the stored direction's orientation: a canonical pivot can flip the
// representative's sign, which would make line parameters jump.
fn normalized_oriented(
    values: [ComplexCoordinate; 3],
) -> Result<[ComplexCoordinate; 3], ProjectiveError> {
    let normalized = normalized(values)?;
    let alignment = (normalized[0] * values[0].conj() + normalized[1] * values[1].conj()).re;
    if alignment < 0.0 {
        Ok(normalized.map(|value| -value))
    } else {
        Ok(normalized)
    }
}

fn real_components(values: [ComplexCoordinate; 3]) -> Renderability<[f64; 3]> {
    let Ok(values) = normalized(values) else {
        return Renderability::NumericallyUncertain;
    };
    let residual = values
        .iter()
        .map(|value| value.im.abs())
        .fold(0.0_f64, f64::max);
    if residual <= STANDARD_PRECISION {
        Renderability::Renderable(values.map(|value| value.re))
    } else if residual < REALITY_AMBIGUITY_LIMIT {
        Renderability::NumericallyUncertain
    } else {
        Renderability::NonReal
    }
}

fn projective_cross_product(
    first: [ComplexCoordinate; 3],
    second: [ComplexCoordinate; 3],
) -> Result<[ComplexCoordinate; 3], ProjectiveError> {
    let result = cross_product(normalized_oriented(first)?, normalized_oriented(second)?);
    if result.iter().all(|value| is_near_zero(*value)) {
        Err(ProjectiveError::NonUniqueIntersection)
    } else {
        Ok(result)
    }
}

fn is_near_zero(value: ComplexCoordinate) -> bool {
    value.norm_sqr() < STANDARD_PRECISION.powi(2)
}

#[cfg(test)]
mod tests {
    use super::{
        ProjectiveLine, ProjectivePoint, RealAffinePoint, Renderability, line_through,
        parallel_through, perpendicular_through,
    };

    #[test]
    fn subnormal_finite_points_keep_reflexivity_and_scale_invariance() {
        let p = ProjectivePoint::new(1.0.into(), 0.0.into(), 1e-320.into()).expect("point");
        let scale = super::ComplexCoordinate::new(3.0, -4.0);
        let scaled = ProjectivePoint::new(scale, 0.0.into(), scale * 1e-320).expect("scaled point");
        let other = ProjectivePoint::new(1.0.into(), 0.0.into(), 2e-320.into())
            .expect("other finite point");
        let infinity = ProjectivePoint::new(1.0.into(), 0.0.into(), 0.0.into()).expect("infinity");
        assert!(p.is_equivalent_to(p));
        assert!(p.is_equivalent_to(scaled));
        assert!(scaled.is_equivalent_to(p));
        assert!(!p.is_equivalent_to(other));
        assert!(!p.is_equivalent_to(infinity));
    }

    #[test]
    fn extreme_finite_points_do_not_merge_with_infinity_or_distinct_subnormals() {
        let tiny = f64::from_bits(1);
        let first = ProjectivePoint::new(1.0.into(), 0.0.into(), tiny.into()).expect("point");
        let second =
            ProjectivePoint::new(1.0.into(), 0.0.into(), (33.0 * tiny).into()).expect("point");
        let scaled =
            ProjectivePoint::new(33.0.into(), 0.0.into(), (33.0 * tiny).into()).expect("point");
        assert!(first.is_equivalent_to(first));
        assert!(first.is_equivalent_to(scaled));
        assert!(scaled.is_equivalent_to(first));
        assert!(!first.is_equivalent_to(second));
        assert!(!second.is_equivalent_to(first));
    }

    #[test]
    fn nonzero_z_survives_normalization_underflow_for_equivalence() {
        let extreme = ProjectivePoint::new(1e308.into(), 0.0.into(), 1e-320.into()).expect("point");
        let infinity = ProjectivePoint::new(1.0.into(), 0.0.into(), 0.0.into()).expect("infinity");
        let scaled = ProjectivePoint::new(5e307.into(), 0.0.into(), 5e-321.into()).expect("scaled");
        assert!(extreme.is_equivalent_to(extreme));
        assert!(extreme.is_equivalent_to(scaled));
        assert!(scaled.is_equivalent_to(extreme));
        assert!(!extreme.is_equivalent_to(infinity));
        assert!(!infinity.is_equivalent_to(extreme));
    }

    #[test]
    fn distinct_far_finite_points_do_not_merge_or_sort_as_infinite() {
        let first = ProjectivePoint::real_affine(1e9, 1.0);
        let second = ProjectivePoint::real_affine(1e9, -1.0);
        let infinity =
            ProjectivePoint::new(1.0.into(), 0.0.into(), 0.0.into()).expect("point at infinity");
        assert!(!first.is_equivalent_to(second));
        assert!(!first.is_equivalent_to(infinity));
        assert_eq!(
            super::compare_points_by_category(&first, &infinity),
            std::cmp::Ordering::Less,
        );
        let complex = ProjectivePoint::new(
            1e9.into(),
            super::ComplexCoordinate::new(0.0, 1.0),
            1.0.into(),
        )
        .expect("complex finite point");
        assert_eq!(
            super::compare_points_by_category(&infinity, &complex),
            std::cmp::Ordering::Less,
        );
        let scale = super::ComplexCoordinate::new(3.0, -4.0);
        let scaled = ProjectivePoint::new(scale * 1e9, scale, scale).expect("scaled point");
        assert!(first.is_equivalent_to(scaled));
        assert!(!scaled.is_equivalent_to(second));
        assert_eq!(
            super::compare_points_by_category(&scaled, &infinity),
            std::cmp::Ordering::Less,
        );
    }

    #[test]
    fn intersection_categories_order_finite_real_before_infinite_and_complex() {
        use super::ComplexCoordinate as C;
        let real_finite = ProjectivePoint::real_affine(2.0, 0.0);
        let real_infinite =
            ProjectivePoint::new(1.0.into(), 0.0.into(), 0.0.into()).expect("point");
        let complex_finite =
            ProjectivePoint::new(C::new(1.0, 1.0), 0.0.into(), 1.0.into()).expect("point");
        let complex_infinite =
            ProjectivePoint::new(1.0.into(), C::new(0.0, 1.0), 0.0.into()).expect("point");
        let mut points = [complex_infinite, real_infinite, complex_finite, real_finite];
        points.sort_by(super::compare_points_by_category);
        assert_eq!(
            points,
            [real_finite, real_infinite, complex_finite, complex_infinite],
        );
    }

    #[test]
    fn circular_point_equivalence_is_independent_of_normalization_pivot() {
        let circular = ProjectivePoint::new(
            1.0.into(),
            super::ComplexCoordinate::new(0.0, 1.0),
            0.0.into(),
        )
        .expect("circular point");
        let computed = ProjectivePoint::new(
            0.999_999_999_999_999_8.into(),
            super::ComplexCoordinate::new(6.655_808_576_739_452e-18, 1.0),
            0.0.into(),
        )
        .expect("computed circular point");
        assert!(computed.is_equivalent_to(circular));
        assert!(circular.is_equivalent_to(computed));
    }

    #[test]
    fn real_extraction_is_invariant_under_complex_homogeneous_scaling() {
        use super::ComplexCoordinate as C;
        for factor in [
            C::new(0.0, 1.0),
            C::new(-3.0, 4.0),
            C::new(1e-200, -1e-200),
            C::new(1e200, 1e200),
        ] {
            let point = ProjectivePoint::new(factor * 2.0, factor * 3.0, factor).expect("point");
            let Renderability::Renderable(point) = point.renderability() else {
                panic!("real point");
            };
            assert!((point.x - 2.0).abs() < 1e-12 && (point.y - 3.0).abs() < 1e-12);
            let line = ProjectiveLine::new(factor, factor * 2.0, factor * -8.0).expect("line");
            let Renderability::Renderable(real) = line.renderability() else {
                panic!("real line");
            };
            assert!((real.a * 2.0 + real.b * 3.0 + real.c).abs() < 1e-12);
            assert!(line.is_incident_with(ProjectivePoint::real_affine(2.0, 3.0)));
        }
    }

    #[test]
    fn scaled_constructions_preserve_incidence_and_degeneracy() {
        use super::ComplexCoordinate as C;
        for factor in [C::new(1e-200, 1e-200), C::new(0.0, 1e200)] {
            let line =
                |a, b, c| ProjectiveLine::new(factor * a, factor * b, factor * c).expect("line");
            let vertical = line(1.0, 0.0, -2.0);
            let horizontal = line(0.0, 1.0, -3.0);
            let intersection = vertical.intersection(horizontal).expect("intersection");
            assert!(vertical.is_incident_with(intersection));
            assert!(horizontal.is_incident_with(intersection));
            assert_eq!(
                vertical
                    .intersection(line(1.0, 0.0, -4.0))
                    .expect("parallel intersection")
                    .renderability(),
                Renderability::AtInfinity,
            );
            assert!(vertical.intersection(line(2.0, 0.0, -4.0)).is_err());
            assert!(vertical.intersection(line(1.0, 0.0, -2.0 - 1e-10)).is_err());
            let parallel = parallel_through(ProjectivePoint::real_affine(5.0, 6.0), vertical)
                .expect("parallel");
            assert!(parallel.is_incident_with(ProjectivePoint::real_affine(5.0, -6.0)));
        }
    }

    #[test]
    fn real_extraction_distinguishes_noise_ambiguity_and_non_real_values() {
        use super::ComplexCoordinate as C;
        for (imaginary, expected) in [(1e-10, 0), (1e-7, 1), (0.1, 2)] {
            let line =
                ProjectiveLine::new(C::new(1.0, 0.0), C::new(0.5, imaginary), C::new(0.0, 0.0))
                    .expect("line");
            let category = match line.renderability() {
                Renderability::Renderable(_) => 0,
                Renderability::NumericallyUncertain => 1,
                Renderability::NonReal => 2,
                Renderability::AtInfinity => 3,
            };
            assert_eq!(category, expected);
            assert_eq!(
                line.coefficients()[1].im.to_bits(),
                imaginary.to_bits(),
                "classification must not modify the complex object",
            );
        }
    }

    #[test]
    fn infinity_and_ill_conditioned_affine_division_are_distinct() {
        let point = |z| ProjectivePoint::new(1.0.into(), 0.0.into(), z).expect("point");
        assert_eq!(point(0.0.into()).renderability(), Renderability::AtInfinity);
        assert_eq!(
            point(1e-12.into()).renderability(),
            Renderability::NumericallyUncertain,
        );
        assert_eq!(
            point(super::ComplexCoordinate::new(0.0, 1e-12)).renderability(),
            Renderability::NumericallyUncertain,
        );
        let non_real = ProjectivePoint::new(
            1.0.into(),
            super::ComplexCoordinate::new(0.0, 1.0),
            0.0.into(),
        )
        .expect("point");
        assert_eq!(non_real.renderability(), Renderability::NonReal);
        assert!(ProjectiveLine::new(f64::NAN.into(), 1.0.into(), 0.0.into()).is_err());
    }

    #[test]
    fn derives_an_incident_line_from_two_points() {
        let point_a = ProjectivePoint::real_affine(0.0, 0.0);
        let point_b = ProjectivePoint::real_affine(2.0, 2.0);

        let line = line_through(point_a, point_b).expect("distinct points define a line");

        assert!(line.is_incident_with(point_a));
        assert!(line.is_incident_with(point_b));
    }

    #[test]
    fn finds_a_finite_intersection() {
        let vertical = ProjectiveLine::new(1.0.into(), 0.0.into(), (-2.0).into())
            .expect("valid vertical line");
        let horizontal = ProjectiveLine::new(0.0.into(), 1.0.into(), (-3.0).into())
            .expect("valid horizontal line");

        assert_eq!(
            vertical
                .intersection(horizontal)
                .expect("unique intersection")
                .renderability(),
            Renderability::Renderable(RealAffinePoint { x: 2.0, y: 3.0 }),
        );
    }

    #[test]
    fn marks_non_real_points_as_not_renderable() {
        let complex_point = ProjectivePoint::new(
            num_complex::Complex64::new(1.0, 1.0),
            0.0.into(),
            1.0.into(),
        )
        .expect("non-zero coordinates");

        assert_eq!(complex_point.renderability(), Renderability::NonReal);
    }

    #[test]
    fn affine_parameter_round_trips_without_an_orientation_seam() {
        for step in 0..720 {
            let angle = f64::from(step) * std::f64::consts::TAU / 720.0;
            let (sin, cos) = angle.sin_cos();
            let line = ProjectiveLine::new(cos.into(), sin.into(), 0.5.into()).expect("line");
            let expected = line.affine_point_at(0.75.into()).expect("point");
            let Renderability::Renderable(expected) = expected.renderability() else {
                panic!("real affine point at angle {angle}");
            };
            let parameter = line.affine_parameter(expected).expect("parameter");
            assert!(
                (parameter - 0.75).abs() < 1e-12,
                "parameter round trip failed at angle {angle}: {parameter}",
            );
        }
    }

    #[test]
    fn constructs_parallel_and_perpendicular_lines() {
        let horizontal =
            ProjectiveLine::new(0.0.into(), 1.0.into(), 0.0.into()).expect("valid horizontal line");
        let point = ProjectivePoint::real_affine(2.0, 3.0);

        let parallel = parallel_through(point, horizontal).expect("finite parallel");
        let perpendicular = perpendicular_through(point, horizontal).expect("finite perpendicular");

        assert!(parallel.is_incident_with(point));
        assert!(perpendicular.is_incident_with(point));
        assert_eq!(parallel.coefficients()[0], 0.0.into());
        assert_eq!(perpendicular.coefficients()[1], 0.0.into());
    }
}
