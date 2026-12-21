//! Exact intersections of straight loci and conics in the complex projective plane.
//!
//! Solutions are returned in a canonical order so that indexed intersection
//! branches stay on the same geometric point while the inputs move. For a line
//! and a conic the order follows the line parameter; for two circles it follows
//! the radical-axis parameter.

use crate::{
    ComplexCoordinate, ProjectiveError, ProjectiveLine, ProjectivePoint, STANDARD_PRECISION,
};

use super::{ComplexProjectiveConic, object::normalized_real_coefficients};

type Homogeneous = [ComplexCoordinate; 3];

/// Returns the points shared by a line and a conic in canonical order.
///
/// Tangency yields one point: the double root is not repeated.
///
/// # Errors
///
/// Returns [`ProjectiveError::NonUniqueIntersection`] when the line lies on a
/// degenerate conic and every point of the line is a solution.
pub(super) fn line_conic(
    line: ProjectiveLine,
    conic: ComplexProjectiveConic,
) -> Result<Vec<ProjectivePoint>, ProjectiveError> {
    let (point, direction) = line_frame(line);
    let (value, slope, curvature) = conic_pair_values(conic, point, direction);
    let parameters = solve_quadratic(curvature, slope, value)?;
    Ok(parameters
        .into_iter()
        .filter_map(|parameter| {
            ProjectivePoint::new(
                point[0] + parameter * direction[0],
                point[1] + parameter * direction[1],
                point[2] + parameter * direction[2],
            )
            .ok()
        })
        .collect())
}

/// Returns the points shared by two conics in canonical order.
///
/// The current conic slice only constructs circles, so this subtracts the two
/// normalized circle equations into their radical axis and intersects it with
/// the first circle.
///
/// # Errors
///
/// Returns [`ProjectiveError::UnsupportedConicIntersection`] when either conic
/// is not a circle, and [`ProjectiveError::NonUniqueIntersection`] when the
/// inputs are the same circle.
pub(super) fn conic_conic(
    first: ComplexProjectiveConic,
    second: ComplexProjectiveConic,
) -> Result<Vec<ProjectivePoint>, ProjectiveError> {
    let first_terms = circle_terms(first).ok_or(ProjectiveError::UnsupportedConicIntersection)?;
    let second_terms = circle_terms(second).ok_or(ProjectiveError::UnsupportedConicIntersection)?;
    let axis = ProjectiveLine::new(
        first_terms[0] - second_terms[0],
        first_terms[1] - second_terms[1],
        first_terms[2] - second_terms[2],
    )
    .map_err(|_| ProjectiveError::NonUniqueIntersection)?;
    line_conic(axis, first)
}

/// Returns `(d, e, f)` for a circle written as `x² + y² + d*x + e*y + f = 0`.
#[allow(
    clippy::many_single_char_names,
    reason = "The coefficient names mirror the homogeneous conic equation."
)]
fn circle_terms(conic: ComplexProjectiveConic) -> Option<[ComplexCoordinate; 3]> {
    let [a, b, c, d, e, f] = normalized_real_coefficients(conic.coefficients())?;
    let magnitude = a.norm().max(1.0);
    if a.norm() <= STANDARD_PRECISION
        || (a - c).norm() > STANDARD_PRECISION * magnitude
        || b.norm() > STANDARD_PRECISION * magnitude
    {
        return None;
    }
    Some([d / a, e / a, f / a])
}

/// Returns a finite point of the line and a direction vector along it.
fn line_frame(line: ProjectiveLine) -> (Homogeneous, Homogeneous) {
    let [a, b, c] = line.coefficients();
    let zero = ComplexCoordinate::new(0.0, 0.0);
    let one = ComplexCoordinate::new(1.0, 0.0);
    let direction = if a.norm() == 0.0 && b.norm() == 0.0 {
        // The line at infinity only has directions inside z = 0.
        [zero, one, zero]
    } else {
        [b, -a, zero]
    };
    let point = if a.norm() >= b.norm() && a.norm() > 0.0 {
        [-c / a, zero, one]
    } else if b.norm() > 0.0 {
        [zero, -c / b, one]
    } else {
        [one, zero, zero]
    };
    (point, direction)
}

/// Returns `(pᵀCp, pᵀCq, qᵀCq)` for the symmetric matrix of the conic.
fn conic_pair_values(
    conic: ComplexProjectiveConic,
    p: Homogeneous,
    q: Homogeneous,
) -> (ComplexCoordinate, ComplexCoordinate, ComplexCoordinate) {
    (
        conic_value(conic, p, p),
        conic_value(conic, p, q),
        conic_value(conic, q, q),
    )
}

/// Evaluates the symmetric bilinear form `leftᵀ C right` of the conic.
#[allow(
    clippy::many_single_char_names,
    reason = "The coefficient names mirror the homogeneous conic equation."
)]
fn conic_value(
    conic: ComplexProjectiveConic,
    left: Homogeneous,
    right: Homogeneous,
) -> ComplexCoordinate {
    let [a, b, c, d, e, f] = conic.coefficients();
    let [lx, ly, lz] = left;
    let [rx, ry, rz] = right;
    let half = ComplexCoordinate::new(0.5, 0.0);
    a * lx * rx
        + half * b * (lx * ry + ly * rx)
        + c * ly * ry
        + half * d * (lx * rz + lz * rx)
        + half * e * (ly * rz + lz * ry)
        + f * lz * rz
}

/// Solves `u*t² + 2*v*t + w = 0` with the principal square root.
fn solve_quadratic(
    u: ComplexCoordinate,
    v: ComplexCoordinate,
    w: ComplexCoordinate,
) -> Result<Vec<ComplexCoordinate>, ProjectiveError> {
    let magnitude = u.norm().max(v.norm()).max(w.norm());
    let epsilon = STANDARD_PRECISION * magnitude;
    if u.norm() <= epsilon {
        if v.norm() <= epsilon {
            return if w.norm() <= epsilon {
                Err(ProjectiveError::NonUniqueIntersection)
            } else {
                Ok(Vec::new())
            };
        }
        return Ok(vec![-w / (2.0 * v)]);
    }
    let discriminant = v * v - u * w;
    if discriminant.norm() <= STANDARD_PRECISION * magnitude * magnitude {
        return Ok(vec![-v / u]);
    }
    let root = discriminant.sqrt();
    Ok(vec![(-v - root) / u, (-v + root) / u])
}

#[cfg(test)]
mod tests {
    use super::{conic_conic, line_conic};
    use crate::{ComplexProjectiveConic, ProjectiveLine, ProjectivePoint};
    use num_complex::Complex64;

    fn circle(center_x: f64, center_y: f64, radius: f64) -> ComplexProjectiveConic {
        ComplexProjectiveConic::circle(
            Complex64::new(center_x, 0.0),
            Complex64::new(center_y, 0.0),
            Complex64::new(radius * radius, 0.0),
        )
    }

    fn line(a: f64, b: f64, c: f64) -> ProjectiveLine {
        ProjectiveLine::new(
            Complex64::new(a, 0.0),
            Complex64::new(b, 0.0),
            Complex64::new(c, 0.0),
        )
        .expect("line")
    }

    fn affine(point: ProjectivePoint) -> (f64, f64) {
        match point.renderability() {
            crate::Renderability::Renderable(point) => (point.x, point.y),
            other => panic!("expected a renderable point, got {other:?}"),
        }
    }

    #[test]
    fn secant_line_cuts_a_circle_in_parameter_order() {
        let points = line_conic(line(0.0, 1.0, 0.0), circle(0.0, 0.0, 1.0)).expect("secant");
        assert_eq!(points.len(), 2);
        let (first_x, first_y) = affine(points[0]);
        let (second_x, second_y) = affine(points[1]);
        assert!((first_x + 1.0).abs() < 1e-9 && first_y.abs() < 1e-9);
        assert!((second_x - 1.0).abs() < 1e-9 && second_y.abs() < 1e-9);
    }

    #[test]
    fn tangent_line_yields_one_point() {
        let points = line_conic(line(0.0, 1.0, -1.0), circle(0.0, 0.0, 1.0)).expect("tangent");
        assert_eq!(points.len(), 1);
        let (x, y) = affine(points[0]);
        assert!(x.abs() < 1e-9 && (y - 1.0).abs() < 1e-9);
    }

    #[test]
    fn missing_line_keeps_complex_conjugate_points() {
        let points = line_conic(line(0.0, 1.0, -2.0), circle(0.0, 0.0, 1.0)).expect("passant");
        assert_eq!(points.len(), 2);
        let mut imaginary: Vec<_> = points
            .iter()
            .map(|point| {
                let [x, y, z] = point.coordinates();
                assert!(x.re.abs() < 1e-9 && (y.re - 2.0).abs() < 1e-9);
                assert!((z.re - 1.0).abs() < 1e-9);
                assert!(y.im.abs() < 1e-9);
                x.im
            })
            .collect();
        imaginary.sort_by(f64::total_cmp);
        assert!((imaginary[0] + 3.0_f64.sqrt()).abs() < 1e-9);
        assert!((imaginary[1] - 3.0_f64.sqrt()).abs() < 1e-9);
    }

    #[test]
    fn two_circles_meet_in_two_ordered_points() {
        let points = conic_conic(circle(0.0, 0.0, 1.0), circle(1.0, 0.0, 1.0)).expect("circles");
        assert_eq!(points.len(), 2);
        let mut ys: Vec<_> = points
            .iter()
            .map(|point| {
                let (x, y) = affine(*point);
                assert!((x - 0.5).abs() < 1e-9);
                y
            })
            .collect();
        ys.sort_by(f64::total_cmp);
        assert!((ys[0] + 3.0_f64.sqrt() / 2.0).abs() < 1e-9);
        assert!((ys[1] - 3.0_f64.sqrt() / 2.0).abs() < 1e-9);
    }

    #[test]
    fn tangent_circles_yield_one_point() {
        let points = conic_conic(circle(0.0, 0.0, 1.0), circle(2.0, 0.0, 1.0)).expect("circles");
        assert_eq!(points.len(), 1);
        let (x, y) = affine(points[0]);
        assert!((x - 1.0).abs() < 1e-9 && y.abs() < 1e-9);
    }

    #[test]
    fn concentric_circles_meet_at_the_circular_points_at_infinity() {
        let points = conic_conic(circle(0.0, 0.0, 2.0), circle(0.0, 0.0, 1.0)).expect("circles");
        assert_eq!(points.len(), 2);
        for point in points {
            let [_, _, z] = point.coordinates();
            assert!(z.norm() < 1e-9, "concentric circles meet only at infinity");
            assert!(!matches!(
                point.renderability(),
                crate::Renderability::Renderable(_)
            ));
        }
    }

    #[test]
    fn identical_circles_are_not_a_unique_intersection() {
        assert_eq!(
            conic_conic(circle(0.0, 0.0, 1.0), circle(0.0, 0.0, 1.0)),
            Err(crate::ProjectiveError::NonUniqueIntersection)
        );
    }
}
