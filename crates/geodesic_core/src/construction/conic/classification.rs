//! Affine classification of a projective conic.

use crate::{
    AffineCircle, AffineConic, AffineEllipse, AffineHyperbola, AffineParabola,
    ComplexProjectiveConic, ConicRenderability, RealAffinePoint, STANDARD_PRECISION,
};

use super::AffineLinePair;
use std::f64::consts::{FRAC_PI_2, PI, TAU};

use super::super::object::normalized_real_coefficients;

impl ComplexProjectiveConic {
    /// Classifies the supported real affine locus of this conic.
    #[allow(
        clippy::many_single_char_names,
        reason = "The names mirror the homogeneous conic equation."
    )]
    #[must_use]
    pub fn renderability(&self) -> ConicRenderability {
        if let Some(circle) = self.circle {
            let values = [circle.center_x, circle.center_y, circle.radius_squared];
            if values
                .iter()
                .any(|value| !value.re.is_finite() || !value.im.is_finite())
            {
                return ConicRenderability::NumericallyUncertain;
            }
            let residual = (2.0 * circle.center_x.im.abs())
                .max(2.0 * circle.center_y.im.abs())
                .max(circle.radius_squared.im.abs());
            if residual > crate::projective::REALITY_AMBIGUITY_LIMIT {
                return ConicRenderability::NonReal;
            }
            if residual > STANDARD_PRECISION {
                return ConicRenderability::NumericallyUncertain;
            }
            let center = RealAffinePoint {
                x: circle.center_x.re,
                y: circle.center_y.re,
            };
            if circle.radius_squared.re < -STANDARD_PRECISION {
                return ConicRenderability::NoRealPoints;
            }
            if circle.radius_squared.re <= STANDARD_PRECISION {
                return ConicRenderability::Renderable(AffineConic::Point(center));
            }
            return ConicRenderability::Renderable(AffineConic::Circle(AffineCircle {
                center,
                radius: circle.radius_squared.re.sqrt(),
            }));
        }
        let [a, b, c, d, e, f] = match self.real_coefficients() {
            Ok(values) => values,
            Err(classification) => return classification,
        };
        let (determinant_quadratic, determinant_full) = conic_determinants([a, b, c, d, e, f]);
        if determinant_quadratic.abs() <= STANDARD_PRECISION {
            return degenerate_renderability([a, b, c, d, e, f], determinant_full);
        }
        central_renderability([a, b, c, d, e, f], determinant_quadratic)
    }

    /// Returns the conic coefficients when they are real within tolerance, or
    /// the classification that explains why they are not.
    #[allow(
        clippy::many_single_char_names,
        reason = "The names mirror the homogeneous conic equation."
    )]
    fn real_coefficients(&self) -> Result<[f64; 6], ConicRenderability> {
        let Some(values) = normalized_real_coefficients(self.coefficients) else {
            return Err(ConicRenderability::NumericallyUncertain);
        };
        let residual = values
            .iter()
            .map(|value| value.im.abs())
            .fold(0.0_f64, f64::max);
        if residual > crate::projective::REALITY_AMBIGUITY_LIMIT {
            return Err(ConicRenderability::NonReal);
        }
        if residual > STANDARD_PRECISION {
            return Err(ConicRenderability::NumericallyUncertain);
        }
        let [a, b, c, d, e, f] = values.map(|value| value.re);
        if [a, b, c, d, e, f].iter().all(|value| value.is_finite()) {
            Ok([a, b, c, d, e, f])
        } else {
            Err(ConicRenderability::NumericallyUncertain)
        }
    }
}

/// Returns the quadratic and full determinant of a conic.
#[allow(
    clippy::many_single_char_names,
    reason = "The names mirror the homogeneous conic equation."
)]
fn conic_determinants([a, b, c, d, e, f]: [f64; 6]) -> (f64, f64) {
    let half_b = b / 2.0;
    (
        a * c - half_b * half_b,
        determinant_real([
            [a, half_b, d / 2.0],
            [half_b, c, e / 2.0],
            [d / 2.0, e / 2.0, f],
        ]),
    )
}

/// Classifies a conic with a singular quadratic part.
#[allow(
    clippy::many_single_char_names,
    reason = "The names mirror the homogeneous conic equation."
)]
fn degenerate_renderability(
    [a, b, c, d, e, f]: [f64; 6],
    determinant_full: f64,
) -> ConicRenderability {
    if determinant_full.abs() <= STANDARD_PRECISION {
        parallel_line_renderability(a, b, c, d, e, f)
    } else {
        parabola_renderability(a, b, c, d, e, f)
    }
}

/// Classifies a conic with a nonsingular quadratic part.
#[allow(
    clippy::many_single_char_names,
    reason = "The names mirror the homogeneous conic equation."
)]
fn central_renderability(
    [a, b, c, d, e, f]: [f64; 6],
    determinant_quadratic: f64,
) -> ConicRenderability {
    let (center, constant) = quadratic_center([a, b, c, d, e, f], determinant_quadratic);
    let (theta, first, second) = eigen(a, b, c);
    if determinant_quadratic > 0.0 {
        return ellipse_renderability(center, constant, theta, first, second);
    }
    if constant.abs() <= STANDARD_PRECISION {
        return intersecting_line_renderability(center, theta, first, second);
    }
    hyperbola_renderability(center, constant, theta, first, second)
}

/// Center of a conic and its translated constant term.
#[allow(
    clippy::many_single_char_names,
    reason = "The names mirror the homogeneous conic equation."
)]
fn quadratic_center([a, b, c, d, e, f]: [f64; 6], determinant: f64) -> (RealAffinePoint, f64) {
    let half_b = b / 2.0;
    let center_x = (-(d / 2.0) * c + half_b * (e / 2.0)) / determinant;
    let center_y = (-a * (e / 2.0) + half_b * (d / 2.0)) / determinant;
    let center = RealAffinePoint {
        x: center_x,
        y: center_y,
    };
    let constant = -((d / 2.0) * center_x + (e / 2.0) * center_y) - f;
    (center, constant)
}

/// Classifies an ellipse, a circle, or an imaginary ellipse.
fn ellipse_renderability(
    center: RealAffinePoint,
    constant: f64,
    theta: f64,
    first: f64,
    second: f64,
) -> ConicRenderability {
    if constant.abs() <= STANDARD_PRECISION {
        return ConicRenderability::Renderable(AffineConic::Point(center));
    }
    // The conic equation is defined up to scale: orient it so that the
    // translated constant is positive.
    let orientation = if constant < 0.0 { -1.0 } else { 1.0 };
    let constant = constant * orientation;
    let first = first * orientation;
    let second = second * orientation;
    if first <= STANDARD_PRECISION || second <= STANDARD_PRECISION {
        return ConicRenderability::NoRealPoints;
    }
    let first_axis = (constant / first).sqrt();
    let second_axis = (constant / second).sqrt();
    let relative = (first - second).abs() / first.abs().max(second.abs()).max(1.0);
    if relative <= STANDARD_PRECISION {
        return ConicRenderability::Renderable(AffineConic::Circle(AffineCircle {
            center,
            radius: first_axis,
        }));
    }
    let (semi_major, semi_minor, rotation) = if first <= second {
        (first_axis, second_axis, theta)
    } else {
        (second_axis, first_axis, theta + FRAC_PI_2)
    };
    ConicRenderability::Renderable(AffineConic::Ellipse(AffineEllipse {
        center,
        semi_major,
        semi_minor,
        rotation: axis_angle(rotation),
    }))
}

/// Classifies a hyperbola.
fn hyperbola_renderability(
    center: RealAffinePoint,
    constant: f64,
    theta: f64,
    first: f64,
    second: f64,
) -> ConicRenderability {
    let first_is_transverse = first * constant > 0.0;
    let transverse = if first_is_transverse { first } else { second };
    let other = if first_is_transverse { second } else { first };
    let rotation = if first_is_transverse {
        theta
    } else {
        theta + FRAC_PI_2
    };
    if transverse.abs() <= STANDARD_PRECISION || other.abs() <= STANDARD_PRECISION {
        return ConicRenderability::Degenerate;
    }
    ConicRenderability::Renderable(AffineConic::Hyperbola(AffineHyperbola {
        center,
        semi_transverse: (constant.abs() / transverse.abs()).sqrt(),
        semi_conjugate: (constant.abs() / other.abs()).sqrt(),
        rotation: axis_angle(rotation),
    }))
}

/// Principal-axis frame of a conic's quadratic part.
struct AxisFrame {
    /// Orientation of the principal axis.
    axis: f64,
    /// Orientation perpendicular to `axis`.
    perpendicular: f64,
    /// Eigenvalue along `axis`.
    lambda: f64,
    /// Linear coefficient along `axis`.
    linear_axis: f64,
    /// Linear coefficient along `perpendicular`.
    linear_perpendicular: f64,
}

#[allow(
    clippy::many_single_char_names,
    reason = "The names mirror the homogeneous conic equation."
)]
fn axis_frame(a: f64, b: f64, c: f64, d: f64, e: f64) -> AxisFrame {
    let (theta, first, second) = eigen(a, b, c);
    let (axis, lambda, perpendicular) = if first.abs() <= second.abs() {
        (theta, second, theta + FRAC_PI_2)
    } else {
        (theta + FRAC_PI_2, first, theta)
    };
    let (axis_sin, axis_cos) = axis.sin_cos();
    let (perpendicular_sin, perpendicular_cos) = perpendicular.sin_cos();
    AxisFrame {
        axis,
        perpendicular,
        lambda,
        linear_axis: d * axis_cos + e * axis_sin,
        linear_perpendicular: d * perpendicular_cos + e * perpendicular_sin,
    }
}

#[allow(
    clippy::many_single_char_names,
    reason = "The names mirror the homogeneous conic equation."
)]
fn parabola_renderability(a: f64, b: f64, c: f64, d: f64, e: f64, f: f64) -> ConicRenderability {
    let AxisFrame {
        axis,
        perpendicular,
        lambda,
        linear_axis,
        linear_perpendicular,
    } = axis_frame(a, b, c, d, e);
    if lambda.abs() <= STANDARD_PRECISION || linear_axis.abs() <= STANDARD_PRECISION {
        return ConicRenderability::Degenerate;
    }
    let (axis_sin, axis_cos) = axis.sin_cos();
    let (perpendicular_sin, perpendicular_cos) = perpendicular.sin_cos();
    let vertex_x = -linear_perpendicular / (2.0 * lambda);
    let vertex_y =
        -(f - linear_perpendicular * linear_perpendicular / (4.0 * lambda)) / linear_axis;
    let signed_focal = -linear_axis / (4.0 * lambda);
    if !signed_focal.is_finite() || signed_focal.abs() <= STANDARD_PRECISION {
        return ConicRenderability::Degenerate;
    }
    let rotation = if signed_focal > 0.0 { axis } else { axis + PI };
    ConicRenderability::Renderable(AffineConic::Parabola(AffineParabola {
        vertex: RealAffinePoint {
            x: vertex_x * perpendicular_cos + vertex_y * axis_cos,
            y: vertex_x * perpendicular_sin + vertex_y * axis_sin,
        },
        focal_length: signed_focal.abs(),
        rotation: direction_angle(rotation),
    }))
}

/// Folds an axis orientation into `[0, π)`.
fn axis_angle(angle: f64) -> f64 {
    angle.rem_euclid(PI)
}

/// Folds an opening direction into `[0, 2π)`.
fn direction_angle(angle: f64) -> f64 {
    angle.rem_euclid(TAU)
}

/// Classifies a singular conic whose quadratic part has rank one.
///
/// The locus is a pair of parallel lines, a double line, or empty.
#[allow(
    clippy::many_single_char_names,
    reason = "The names mirror the homogeneous conic equation."
)]
fn parallel_line_renderability(
    a: f64,
    b: f64,
    c: f64,
    d: f64,
    e: f64,
    f: f64,
) -> ConicRenderability {
    let AxisFrame {
        lambda,
        linear_axis,
        linear_perpendicular,
        perpendicular,
        ..
    } = axis_frame(a, b, c, d, e);
    if lambda.abs() <= STANDARD_PRECISION {
        return ConicRenderability::Degenerate;
    }
    let (perpendicular_sin, perpendicular_cos) = perpendicular.sin_cos();
    let scale = linear_perpendicular
        .abs()
        .max(lambda.abs())
        .max(f.abs())
        .max(1.0);
    if linear_axis.abs() > STANDARD_PRECISION * scale {
        return parabola_renderability(a, b, c, d, e, f);
    }
    let discriminant = linear_perpendicular * linear_perpendicular - 4.0 * lambda * f;
    let tolerance = STANDARD_PRECISION * scale * scale;
    if discriminant < -tolerance {
        return ConicRenderability::NoRealPoints;
    }
    if discriminant.abs() <= tolerance {
        let offset = -linear_perpendicular / (2.0 * lambda);
        return ConicRenderability::Renderable(AffineConic::DoubleLine(line_from_normal(
            perpendicular_cos,
            perpendicular_sin,
            offset,
        )));
    }
    let root = discriminant.sqrt();
    let first_offset = (-linear_perpendicular - root) / (2.0 * lambda);
    let second_offset = (-linear_perpendicular + root) / (2.0 * lambda);
    ConicRenderability::Renderable(AffineConic::LinePair(AffineLinePair {
        first: line_from_normal(perpendicular_cos, perpendicular_sin, first_offset),
        second: line_from_normal(perpendicular_cos, perpendicular_sin, second_offset),
    }))
}

/// Splits a singular central conic into its two real line components.
fn intersecting_line_renderability(
    center: RealAffinePoint,
    theta: f64,
    first: f64,
    second: f64,
) -> ConicRenderability {
    let (positive, positive_angle) = if first > 0.0 {
        (first, theta)
    } else {
        (second, theta + FRAC_PI_2)
    };
    let negative = if first > 0.0 { second } else { first };
    if positive <= STANDARD_PRECISION || negative >= -STANDARD_PRECISION {
        return ConicRenderability::Degenerate;
    }
    let root_positive = positive.sqrt();
    let root_negative = (-negative).sqrt();
    let (positive_sin, positive_cos) = positive_angle.sin_cos();
    let (negative_sin, negative_cos) = (positive_angle + FRAC_PI_2).sin_cos();
    let line = |sign: f64| {
        let normal_x = root_positive * positive_cos + sign * root_negative * negative_cos;
        let normal_y = root_positive * positive_sin + sign * root_negative * negative_sin;
        let length = normal_x.hypot(normal_y);
        let (normal_x, normal_y) = (normal_x / length, normal_y / length);
        crate::RealAffineLine {
            a: normal_x,
            b: normal_y,
            c: -(normal_x * center.x + normal_y * center.y),
        }
    };
    ConicRenderability::Renderable(AffineConic::LinePair(AffineLinePair {
        first: line(1.0),
        second: line(-1.0),
    }))
}

fn line_from_normal(normal_x: f64, normal_y: f64, offset: f64) -> crate::RealAffineLine {
    crate::RealAffineLine {
        a: normal_x,
        b: normal_y,
        c: -offset,
    }
}

/// Returns `(theta, lambda1, lambda2)` for `A = [[a, b/2], [b/2, c]]`.
///
/// The first eigenvector is `(cos theta, sin theta)` with eigenvalue
/// `lambda1`; the second is perpendicular with `lambda2`.
fn eigen(a: f64, b: f64, c: f64) -> (f64, f64, f64) {
    let half_b = b / 2.0;
    let theta = 0.5 * (2.0 * half_b).atan2(a - c);
    let (sin, cos) = theta.sin_cos();
    let first = a * cos * cos + 2.0 * half_b * cos * sin + c * sin * sin;
    let second = a * sin * sin - 2.0 * half_b * cos * sin + c * cos * cos;
    (theta, first, second)
}

fn determinant_real(matrix: [[f64; 3]; 3]) -> f64 {
    matrix[0][0] * (matrix[1][1] * matrix[2][2] - matrix[1][2] * matrix[2][1])
        - matrix[0][1] * (matrix[1][0] * matrix[2][2] - matrix[1][2] * matrix[2][0])
        + matrix[0][2] * (matrix[1][0] * matrix[2][1] - matrix[1][1] * matrix[2][0])
}
