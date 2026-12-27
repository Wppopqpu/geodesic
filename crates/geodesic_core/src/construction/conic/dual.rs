//! Dual-conic operations in the complex projective plane.

use super::super::intersection::line_conic_with_multiplicity;
use super::super::object::{ComplexProjectiveConic, PolarConicMode, determinant3};
use crate::{
    ComplexCoordinate, ProjectiveError, ProjectiveLine, ProjectivePoint, STANDARD_PRECISION,
};

impl ComplexProjectiveConic {
    /// Returns the symmetric matrix of the dual conic.
    ///
    /// If the primal conic is `p^T Q p = 0`, this returns a projectively
    /// equivalent form of `adj(Q)`. The primal matrix is normalized before
    /// taking its adjugate to keep the operation finite under homogeneous
    /// coefficient scaling.
    ///
    /// The primal conic must be non-degenerate.
    ///
    /// # Errors
    ///
    /// Returns [`ProjectiveError::DegenerateConic`] for a singular or
    /// numerically unusable primal conic.
    pub fn dual_conic_matrix(&self) -> Result<[[ComplexCoordinate; 3]; 3], ProjectiveError> {
        let matrix = normalized_conic_matrix(self.coefficients())?;
        Ok(adjugate(matrix))
    }

    /// Returns the coefficient form of the dual conic.
    ///
    /// The coefficient order is `[a, b, c, d, e, f]` for
    /// `a*l_x^2 + b*l_x*l_y + c*l_y^2 + d*l_x*l_z + e*l_y*l_z + f*l_z^2`.
    /// Consequently, the off-diagonal entries of the dual matrix are doubled
    /// in this array, just as they are for the primal conic.
    ///
    /// # Errors
    ///
    /// Returns [`ProjectiveError::DegenerateConic`] for a singular or
    /// numerically unusable primal conic.
    pub fn dual_conic_coefficients(&self) -> Result<[ComplexCoordinate; 6], ProjectiveError> {
        let matrix = self.dual_conic_matrix()?;
        let two = ComplexCoordinate::new(2.0, 0.0);
        Ok([
            matrix[0][0],
            two * matrix[0][1],
            matrix[1][1],
            two * matrix[0][2],
            two * matrix[1][2],
            matrix[2][2],
        ])
    }

    /// Returns the matrix of a conic-to-conic polarity.
    ///
    /// For reference matrix `R` and target matrix `T`, `PolarLines` uses
    /// `R^-1 T R^-1`, represented projectively as `adj(R) T adj(R)`.
    /// `PoleLocus` uses `R T^-1 R`, represented as `R adj(T) R`.
    ///
    /// # Errors
    ///
    /// Returns [`ProjectiveError::DegenerateConic`] when either input conic is
    /// singular or numerically unusable.
    pub fn polar_conic_matrix(
        &self,
        target: &Self,
        mode: PolarConicMode,
    ) -> Result<[[ComplexCoordinate; 3]; 3], ProjectiveError> {
        let reference = normalized_conic_matrix(self.coefficients())?;
        let target = normalized_conic_matrix(target.coefficients())?;
        let matrix = match mode {
            PolarConicMode::PolarLines => {
                let inverse_reference = adjugate(reference);
                multiply(multiply(inverse_reference, target), inverse_reference)
            }
            PolarConicMode::PoleLocus => {
                let inverse_target = adjugate(target);
                multiply(multiply(reference, inverse_target), reference)
            }
        };
        normalize_matrix(matrix)
    }

    /// Builds the ordinary conic represented by a conic-to-conic polarity.
    ///
    /// # Errors
    ///
    /// Returns [`ProjectiveError::DegenerateConic`] when either input conic is
    /// singular or the resulting matrix is numerically unusable.
    pub fn polar_conic(
        &self,
        target: &Self,
        mode: PolarConicMode,
    ) -> Result<Self, ProjectiveError> {
        Ok(Self {
            coefficients: matrix_coefficients(self.polar_conic_matrix(target, mode)?),
            circle: None,
        })
    }

    /// Returns the polar line of a projective point.
    ///
    /// For the primal matrix `Q`, the polar is the line represented by `Q*p`.
    /// Points on the conic therefore produce their tangent lines.
    ///
    /// # Errors
    ///
    /// Returns [`ProjectiveError::DegenerateConic`] when the conic is
    /// degenerate.
    pub fn polar_line(&self, point: ProjectivePoint) -> Result<ProjectiveLine, ProjectiveError> {
        let matrix = normalized_conic_matrix(self.coefficients())?;
        let coefficients = matrix_times_vector(matrix, point.coordinates());
        ProjectiveLine::new(coefficients[0], coefficients[1], coefficients[2])
    }

    /// Returns the pole of a projective line with respect to the conic.
    ///
    /// For a line represented by `l`, the pole is projectively represented by
    /// `adj(Q)*l`. This operation is defined for every line of a non-degenerate
    /// conic; [`Self::tangent_point`] additionally checks tangency.
    ///
    /// # Errors
    ///
    /// Returns [`ProjectiveError::DegenerateConic`] when the conic is
    /// degenerate.
    pub fn pole_point(&self, line: ProjectiveLine) -> Result<ProjectivePoint, ProjectiveError> {
        let dual = self.dual_conic_matrix()?;
        let coordinates = matrix_times_vector(dual, line.coefficients());
        ProjectivePoint::new(coordinates[0], coordinates[1], coordinates[2])
    }

    /// Returns all tangent lines from a projective point.
    ///
    /// The result contains each candidate line and its intersection
    /// multiplicity with the dual conic. A point on the primal conic therefore
    /// has one tangent candidate with multiplicity two. Candidate ordering is
    /// deliberately inherited from the low-level intersection solver and is
    /// not part of this API's semantics.
    ///
    /// # Errors
    ///
    /// Returns [`ProjectiveError::DegenerateConic`] when the conic is
    /// degenerate, or a conic-intersection error when the dual intersection
    /// cannot be computed.
    pub fn tangent_lines_from_point(
        &self,
        point: ProjectivePoint,
    ) -> Result<Vec<(ProjectiveLine, usize)>, ProjectiveError> {
        let dual = ComplexProjectiveConic {
            coefficients: self.dual_conic_coefficients()?,
            circle: None,
        };
        let point_dual_line = ProjectiveLine::new(
            point.coordinates()[0],
            point.coordinates()[1],
            point.coordinates()[2],
        )?;
        line_conic_with_multiplicity(point_dual_line, dual)?
            .into_iter()
            .map(|(line, multiplicity)| {
                Ok((
                    ProjectiveLine::new(
                        line.coordinates()[0],
                        line.coordinates()[1],
                        line.coordinates()[2],
                    )?,
                    multiplicity,
                ))
            })
            .collect()
    }

    /// Returns the contact point of a tangent line, also called its pole.
    ///
    /// Unlike [`Self::pole_point`], this method rejects non-tangent lines.
    ///
    /// # Errors
    ///
    /// Returns [`ProjectiveError::NotTangentLine`] when `line` is not on the
    /// dual conic, or [`ProjectiveError::DegenerateConic`] when the conic is
    /// degenerate.
    pub fn tangent_point(&self, line: ProjectiveLine) -> Result<ProjectivePoint, ProjectiveError> {
        let dual = ComplexProjectiveConic {
            coefficients: self.dual_conic_coefficients()?,
            circle: None,
        };
        let line_as_point = ProjectivePoint::new(
            line.coefficients()[0],
            line.coefficients()[1],
            line.coefficients()[2],
        )?;
        if !dual.is_incident_with(line_as_point) {
            return Err(ProjectiveError::NotTangentLine);
        }
        self.pole_point(line)
    }
}

#[allow(
    clippy::many_single_char_names,
    reason = "The coefficient names mirror the homogeneous conic equation."
)]
fn normalized_conic_matrix(
    coefficients: [ComplexCoordinate; 6],
) -> Result<[[ComplexCoordinate; 3]; 3], ProjectiveError> {
    let [a, b, c, d, e, f] = coefficients;
    let half = ComplexCoordinate::new(0.5, 0.0);
    let matrix = [
        [a, half * b, half * d],
        [half * b, c, half * e],
        [half * d, half * e, f],
    ];
    let scale = matrix
        .iter()
        .flatten()
        .map(|value| value.re.abs().max(value.im.abs()))
        .fold(0.0_f64, f64::max);
    if !scale.is_finite() || scale <= 0.0 {
        return Err(ProjectiveError::DegenerateConic);
    }
    let matrix = matrix.map(|row| row.map(|value| value / scale));
    normalize_matrix(matrix)
}

fn normalize_matrix(
    matrix: [[ComplexCoordinate; 3]; 3],
) -> Result<[[ComplexCoordinate; 3]; 3], ProjectiveError> {
    let scale = matrix
        .iter()
        .flatten()
        .map(|value| value.re.abs().max(value.im.abs()))
        .fold(0.0_f64, f64::max);
    if !scale.is_finite() || scale <= 0.0 {
        return Err(ProjectiveError::DegenerateConic);
    }
    let matrix = matrix.map(|row| row.map(|value| value / scale));
    let determinant = determinant3(matrix);
    if !determinant.re.is_finite()
        || !determinant.im.is_finite()
        || determinant.norm() <= STANDARD_PRECISION
    {
        return Err(ProjectiveError::DegenerateConic);
    }
    Ok(matrix)
}

fn matrix_coefficients(matrix: [[ComplexCoordinate; 3]; 3]) -> [ComplexCoordinate; 6] {
    let two = ComplexCoordinate::new(2.0, 0.0);
    let half = ComplexCoordinate::new(0.5, 0.0);
    [
        matrix[0][0],
        two * (matrix[0][1] + matrix[1][0]) * half,
        matrix[1][1],
        two * (matrix[0][2] + matrix[2][0]) * half,
        two * (matrix[1][2] + matrix[2][1]) * half,
        matrix[2][2],
    ]
}

fn adjugate(matrix: [[ComplexCoordinate; 3]; 3]) -> [[ComplexCoordinate; 3]; 3] {
    [
        [
            matrix[1][1] * matrix[2][2] - matrix[1][2] * matrix[2][1],
            matrix[0][2] * matrix[2][1] - matrix[0][1] * matrix[2][2],
            matrix[0][1] * matrix[1][2] - matrix[0][2] * matrix[1][1],
        ],
        [
            matrix[1][2] * matrix[2][0] - matrix[1][0] * matrix[2][2],
            matrix[0][0] * matrix[2][2] - matrix[0][2] * matrix[2][0],
            matrix[0][2] * matrix[1][0] - matrix[0][0] * matrix[1][2],
        ],
        [
            matrix[1][0] * matrix[2][1] - matrix[1][1] * matrix[2][0],
            matrix[0][1] * matrix[2][0] - matrix[0][0] * matrix[2][1],
            matrix[0][0] * matrix[1][1] - matrix[0][1] * matrix[1][0],
        ],
    ]
}

fn matrix_times_vector(
    matrix: [[ComplexCoordinate; 3]; 3],
    vector: [ComplexCoordinate; 3],
) -> [ComplexCoordinate; 3] {
    matrix.map(|row| {
        row.into_iter()
            .zip(vector)
            .map(|(coefficient, coordinate)| coefficient * coordinate)
            .sum()
    })
}

fn multiply(
    left: [[ComplexCoordinate; 3]; 3],
    right: [[ComplexCoordinate; 3]; 3],
) -> [[ComplexCoordinate; 3]; 3] {
    std::array::from_fn(|row| {
        std::array::from_fn(|column| {
            (0..3)
                .map(|index| left[row][index] * right[index][column])
                .sum()
        })
    })
}
