//! Construction, center, and locus parameterization of projective conics.

use crate::{
    ComplexCoordinate, ComplexProjectiveConic, LocusParameter, ProjectiveError, ProjectivePoint,
    RealAffinePoint, Renderability, STANDARD_PRECISION, real_affine_point,
};

use super::super::object::normalized_real_coefficients;

impl ComplexProjectiveConic {
    /// The unique conic through five points in general position.
    ///
    /// # Errors
    ///
    /// Returns [`ProjectiveError::DegenerateConic`] when the points do not
    /// determine a unique conic.
    pub(crate) fn through_five_points(
        points: [ProjectivePoint; 5],
    ) -> Result<Self, ProjectiveError> {
        let rows = points.map(|point| {
            let [x, y, z] = point.coordinates();
            [x * x, x * y, y * y, x * z, y * z, z * z]
        });
        let coefficients = null_vector(rows).ok_or(ProjectiveError::DegenerateConic)?;
        Ok(Self {
            coefficients,
            circle: None,
        })
    }

    /// The ellipse with the given foci passing through a point.
    ///
    /// # Errors
    ///
    /// Returns [`ProjectiveError::NonRealAffinePoint`] for non-real input and
    /// [`ProjectiveError::DegenerateConic`] when the foci or point do not
    /// determine a non-degenerate ellipse.
    pub(crate) fn ellipse_foci_point(
        first_focus: ProjectivePoint,
        second_focus: ProjectivePoint,
        point: ProjectivePoint,
    ) -> Result<Self, ProjectiveError> {
        let first = real_affine_point(first_focus)?;
        let second = real_affine_point(second_focus)?;
        let point = real_affine_point(point)?;
        let focal = first.distance_to(second);
        if focal <= STANDARD_PRECISION {
            return Err(ProjectiveError::DegenerateConic);
        }
        let semi_major = f64::midpoint(point.distance_to(first), point.distance_to(second));
        let semi_minor_squared = semi_major * semi_major - (focal / 2.0) * (focal / 2.0);
        if semi_major <= focal / 2.0 + STANDARD_PRECISION
            || semi_minor_squared <= STANDARD_PRECISION
        {
            return Err(ProjectiveError::DegenerateConic);
        }
        Ok(centered_axes_conic(
            midpoint(first, second),
            direction(first, second),
            semi_major,
            semi_minor_squared.sqrt(),
            1.0,
        ))
    }

    /// The hyperbola with the given foci passing through a point.
    ///
    /// # Errors
    ///
    /// Returns [`ProjectiveError::NonRealAffinePoint`] for non-real input and
    /// [`ProjectiveError::DegenerateConic`] when the foci or point do not
    /// determine a non-degenerate hyperbola.
    pub(crate) fn hyperbola_foci_point(
        first_focus: ProjectivePoint,
        second_focus: ProjectivePoint,
        point: ProjectivePoint,
    ) -> Result<Self, ProjectiveError> {
        let first = real_affine_point(first_focus)?;
        let second = real_affine_point(second_focus)?;
        let point = real_affine_point(point)?;
        let focal = first.distance_to(second);
        if focal <= STANDARD_PRECISION {
            return Err(ProjectiveError::DegenerateConic);
        }
        let semi_transverse = (point.distance_to(first) - point.distance_to(second)).abs() / 2.0;
        let semi_conjugate_squared =
            (focal / 2.0) * (focal / 2.0) - semi_transverse * semi_transverse;
        if semi_transverse <= STANDARD_PRECISION || semi_conjugate_squared <= STANDARD_PRECISION {
            return Err(ProjectiveError::DegenerateConic);
        }
        Ok(centered_axes_conic(
            midpoint(first, second),
            direction(first, second),
            semi_transverse,
            semi_conjugate_squared.sqrt(),
            -1.0,
        ))
    }

    /// The parabola with a focus and a directrix.
    ///
    /// # Errors
    ///
    /// Returns [`ProjectiveError::NonRealAffinePoint`] for a non-real focus,
    /// [`ProjectiveError::NonRealAffineLine`] for a non-real directrix, and
    /// [`ProjectiveError::DegenerateConic`] when the focus lies on it.
    #[allow(
        clippy::many_single_char_names,
        reason = "The names mirror the homogeneous conic equation."
    )]
    pub(crate) fn parabola_focus_directrix(
        focus: ProjectivePoint,
        directrix: crate::ProjectiveLine,
    ) -> Result<Self, ProjectiveError> {
        let focus = real_affine_point(focus)?;
        let Renderability::Renderable(directrix) = directrix.renderability() else {
            return Err(ProjectiveError::NonRealAffineLine);
        };
        let distance = directrix.a * focus.x + directrix.b * focus.y + directrix.c;
        if distance.abs() <= STANDARD_PRECISION {
            return Err(ProjectiveError::DegenerateConic);
        }
        let (nx, ny) = (directrix.a, directrix.b);
        let a = 1.0 - nx * nx;
        let b = -2.0 * nx * ny;
        let c = 1.0 - ny * ny;
        let d = -2.0 * focus.x - 2.0 * directrix.c * nx;
        let e = -2.0 * focus.y - 2.0 * directrix.c * ny;
        let f = focus.x * focus.x + focus.y * focus.y - directrix.c * directrix.c;
        Ok(Self::normalized(
            [a, b, c, d, e, f].map(ComplexCoordinate::from),
        ))
    }

    /// Builds a conic from coefficients with a canonical projective scale.
    pub(super) fn normalized(coefficients: [ComplexCoordinate; 6]) -> Self {
        let pivot = coefficients
            .iter()
            .copied()
            .max_by(|left, right| left.norm().total_cmp(&right.norm()))
            .filter(|pivot| pivot.norm() > 0.0)
            .unwrap_or_else(|| ComplexCoordinate::new(1.0, 0.0));
        Self {
            coefficients: coefficients.map(|value| value / pivot),
            circle: None,
        }
    }

    /// Returns a point on the conic for a locus parameter.
    ///
    /// Circles keep the polar-angle parameterization. Other conics use a
    /// rational parameterization from a canonical smooth point, so one real
    /// parameter covers the whole real locus apart from one point.
    ///
    /// # Errors
    ///
    /// Returns [`ProjectiveError`] when the conic has no usable point or the
    /// parameter maps to an undefined point.
    pub fn point_at_locus_parameter(
        &self,
        parameter: LocusParameter,
    ) -> Result<ProjectivePoint, ProjectiveError> {
        self.locus_parameterization()?.point(parameter.value())
    }

    /// Prepares the locus parameterization for repeated evaluation.
    ///
    /// This resolves the circle-angle or rational-line-pencil form once, so
    /// cursor tracking can evaluate many parameters without rebuilding it.
    ///
    /// # Errors
    ///
    /// Returns [`ProjectiveError`] when the conic has no usable point for a
    /// parameterization.
    pub fn locus_parameterization(&self) -> Result<LocusParameterization, ProjectiveError> {
        let kind = match self.angle_parameterization() {
            Ok(kind) => kind,
            Err(ProjectiveError::UnsupportedConicParameterization) => {
                return self.rational_parameterization();
            }
            Err(error) => return Err(error),
        };
        Ok(LocusParameterization { kind })
    }

    /// The polar-angle form around the (possibly complex) circle center.
    #[allow(
        clippy::many_single_char_names,
        reason = "The coefficient names mirror the homogeneous conic equation."
    )]
    fn angle_parameterization(&self) -> Result<LocusParameterizationKind, ProjectiveError> {
        if let Some(circle) = self.circle {
            return Ok(LocusParameterizationKind::Angle {
                center_x: circle.center_x,
                center_y: circle.center_y,
                radius: circle.radius_squared.sqrt(),
            });
        }
        let [a, b, c, d, e, f] = normalized_real_coefficients(self.coefficients)
            .ok_or(ProjectiveError::UnsupportedConicParameterization)?;
        if a.norm() <= STANDARD_PRECISION {
            return Err(ProjectiveError::UnsupportedConicParameterization);
        }
        let unit = ComplexCoordinate::new(1.0, 0.0);
        let b = b / a;
        let c = c / a;
        let d = d / a;
        let e = e / a;
        let f = f / a;
        if b.norm() > STANDARD_PRECISION || (c - unit).norm() > STANDARD_PRECISION {
            return Err(ProjectiveError::UnsupportedConicParameterization);
        }
        let center_x = -d / 2.0;
        let center_y = -e / 2.0;
        let radius = (center_x * center_x + center_y * center_y - f).sqrt();
        Ok(LocusParameterizationKind::Angle {
            center_x,
            center_y,
            radius,
        })
    }

    /// Rational parameterization from a smooth point and a line pencil.
    #[allow(
        clippy::many_single_char_names,
        reason = "The names mirror the homogeneous conic equation."
    )]
    fn rational_parameterization(&self) -> Result<LocusParameterization, ProjectiveError> {
        let anchor = super::super::intersection::point_on_conic(*self)?;
        let (line_zero, line_one) = super::super::intersection::two_lines_through(anchor)?;
        let [a, b, c, d, e, f] = self.coefficients;
        let half = ComplexCoordinate::new(0.5, 0.0);
        let matrix = [
            [a, half * b, half * d],
            [half * b, c, half * e],
            [half * d, half * e, f],
        ];
        Ok(LocusParameterization {
            kind: LocusParameterizationKind::Rational(Box::new(RationalLocus {
                anchor: anchor.coordinates(),
                line_zero: line_zero.coefficients(),
                line_one: line_one.coefficients(),
                matrix,
            })),
        })
    }

    /// Returns the conic center, or its point at infinity for a parabola.
    ///
    /// # Errors
    ///
    /// Returns [`ProjectiveError::DegenerateConic`] when the center is not
    /// uniquely defined.
    #[allow(
        clippy::many_single_char_names,
        reason = "The names mirror the homogeneous conic equation."
    )]
    pub fn center(&self) -> Result<ProjectivePoint, ProjectiveError> {
        if let Some(circle) = self.circle {
            return ProjectivePoint::new(circle.center_x, circle.center_y, 1.0.into());
        }
        let [a, b, c, d, e, _] = self.coefficients;
        let half_b = b / 2.0;
        let half_d = d / 2.0;
        let half_e = e / 2.0;
        let determinant = a * c - half_b * half_b;
        if determinant.norm() > STANDARD_PRECISION {
            let x = (-half_d * c + half_b * half_e) / determinant;
            let y = (-a * half_e + half_b * half_d) / determinant;
            return ProjectivePoint::new(x, y, ComplexCoordinate::new(1.0, 0.0))
                .map_err(|_| ProjectiveError::DegenerateConic);
        }
        let zero = ComplexCoordinate::new(0.0, 0.0);
        let one = ComplexCoordinate::new(1.0, 0.0);
        let (x, y) = if half_b.norm() > STANDARD_PRECISION {
            (half_b, -a)
        } else if a.norm() > STANDARD_PRECISION {
            (zero, one)
        } else {
            (one, zero)
        };
        ProjectivePoint::new(x, y, zero).map_err(|_| ProjectiveError::DegenerateConic)
    }
}

/// Builds `± x²/a² + y²/b² = 1` rotated by the direction between two points.
#[allow(
    clippy::many_single_char_names,
    reason = "The names mirror the homogeneous conic equation."
)]
fn centered_axes_conic(
    center: RealAffinePoint,
    rotation: f64,
    semi_x: f64,
    semi_y: f64,
    sign: f64,
) -> ComplexProjectiveConic {
    let (sine, cosine) = rotation.sin_cos();
    let inverse_x = 1.0 / (semi_x * semi_x);
    let inverse_y = sign / (semi_y * semi_y);
    let a = inverse_x * cosine * cosine + inverse_y * sine * sine;
    let b = 2.0 * (inverse_x - inverse_y) * cosine * sine;
    let c = inverse_x * sine * sine + inverse_y * cosine * cosine;
    let d = -2.0 * (a * center.x + (b / 2.0) * center.y);
    let e = -2.0 * ((b / 2.0) * center.x + c * center.y);
    let f = a * center.x * center.x + b * center.x * center.y + c * center.y * center.y - 1.0;
    ComplexProjectiveConic::normalized([a, b, c, d, e, f].map(ComplexCoordinate::from))
}
/// Returns a non-zero vector in the null space of a full-rank `5 × 6` matrix.
fn null_vector(mut rows: [[ComplexCoordinate; 6]; 5]) -> Option<[ComplexCoordinate; 6]> {
    let mut pivots = Vec::new();
    let mut pivot_row = 0;
    for column in 0..6 {
        let Some(column) = eliminate_column(&mut rows, column, pivot_row) else {
            continue;
        };
        pivots.push(column);
        pivot_row += 1;
        if pivot_row == 5 {
            break;
        }
    }
    if pivot_row < 5 {
        return None;
    }
    let free = (0..6).find(|column| !pivots.contains(column))?;
    let mut solution = [ComplexCoordinate::new(0.0, 0.0); 6];
    solution[free] = ComplexCoordinate::new(1.0, 0.0);
    for (row, column) in pivots.iter().enumerate() {
        solution[*column] = -rows[row][free];
    }
    let pivot = solution
        .iter()
        .copied()
        .max_by(|left, right| left.norm().total_cmp(&right.norm()))?;
    (pivot.norm() > 0.0).then(|| solution.map(|value| value / pivot))
}

/// Normalizes one pivot column and eliminates it from the other rows,
/// returning the column index when it held a pivot.
fn eliminate_column(
    rows: &mut [[ComplexCoordinate; 6]; 5],
    column: usize,
    pivot_row: usize,
) -> Option<usize> {
    let (best, norm) = (pivot_row..5)
        .map(|row| (row, rows[row][column].norm()))
        .max_by(|left, right| left.1.total_cmp(&right.1))?;
    if norm <= STANDARD_PRECISION {
        return None;
    }
    rows.swap(pivot_row, best);
    let pivot = rows[pivot_row][column];
    for value in &mut rows[pivot_row] {
        *value /= pivot;
    }
    eliminate_from_other_rows(rows, column, pivot_row);
    Some(column)
}

/// Subtracts the normalized pivot row from every other row.
fn eliminate_from_other_rows(
    rows: &mut [[ComplexCoordinate; 6]; 5],
    column: usize,
    pivot_row: usize,
) {
    for row in 0..5 {
        if row == pivot_row {
            continue;
        }
        let factor = rows[row][column];
        if factor.norm() == 0.0 {
            continue;
        }
        let pivot_values = rows[pivot_row];
        for (value, pivot) in rows[row].iter_mut().zip(pivot_values) {
            *value -= factor * pivot;
        }
    }
}
/// A conic's locus parameterization, prepared for repeated evaluation.
///
/// [`ComplexProjectiveConic::locus_parameterization`] resolves the circle-angle
/// or rational-line-pencil form once; [`Self::point`] then evaluates parameters
/// cheaply.
#[derive(Clone, Debug)]
pub struct LocusParameterization {
    kind: LocusParameterizationKind,
}

#[derive(Clone, Debug)]
enum LocusParameterizationKind {
    /// Polar-angle form around a possibly complex circle center.
    Angle {
        center_x: ComplexCoordinate,
        center_y: ComplexCoordinate,
        radius: ComplexCoordinate,
    },
    /// Rational form from a smooth point and a line pencil.
    Rational(Box<RationalLocus>),
}

/// The fixed data of a rational conic parameterization.
#[derive(Clone, Debug)]
struct RationalLocus {
    anchor: [ComplexCoordinate; 3],
    line_zero: [ComplexCoordinate; 3],
    line_one: [ComplexCoordinate; 3],
    matrix: [[ComplexCoordinate; 3]; 3],
}

impl LocusParameterization {
    /// Returns the conic point at `parameter`.
    ///
    /// # Errors
    ///
    /// Returns [`ProjectiveError`] when the parameter maps to an undefined
    /// point.
    pub fn point(&self, parameter: ComplexCoordinate) -> Result<ProjectivePoint, ProjectiveError> {
        match &self.kind {
            LocusParameterizationKind::Angle {
                center_x,
                center_y,
                radius,
            } => {
                let (sin, cos) = (parameter.sin(), parameter.cos());
                ProjectivePoint::new(
                    *center_x + *radius * cos,
                    *center_y + *radius * sin,
                    ComplexCoordinate::new(1.0, 0.0),
                )
            }
            LocusParameterizationKind::Rational(rational) => rational.point(parameter),
        }
    }
}

impl RationalLocus {
    fn point(&self, parameter: ComplexCoordinate) -> Result<ProjectivePoint, ProjectiveError> {
        let Self {
            anchor,
            line_zero,
            line_one,
            matrix,
        } = self;
        let zero = ComplexCoordinate::new(0.0, 0.0);
        let direction = [
            line_zero[1] + parameter * line_one[1],
            -(line_zero[0] + parameter * line_one[0]),
            zero,
        ];
        let mut linear = zero;
        let mut quadratic = zero;
        for row in 0..3 {
            for column in 0..3 {
                linear += anchor[row] * matrix[row][column] * direction[column];
                quadratic += direction[row] * matrix[row][column] * direction[column];
            }
        }
        if quadratic.norm() > STANDARD_PRECISION {
            let scale = -2.0 * linear / quadratic;
            return ProjectivePoint::new(
                anchor[0] + scale * direction[0],
                anchor[1] + scale * direction[1],
                anchor[2] + scale * direction[2],
            )
            .map_err(|_| ProjectiveError::IntersectionBranchMissing);
        }
        ProjectivePoint::new(direction[0], direction[1], direction[2])
            .map_err(|_| ProjectiveError::UndefinedInfinityPoint)
    }
}

fn midpoint(first: RealAffinePoint, second: RealAffinePoint) -> RealAffinePoint {
    RealAffinePoint {
        x: f64::midpoint(first.x, second.x),
        y: f64::midpoint(first.y, second.y),
    }
}

fn direction(first: RealAffinePoint, second: RealAffinePoint) -> f64 {
    (second.y - first.y).atan2(second.x - first.x)
}
