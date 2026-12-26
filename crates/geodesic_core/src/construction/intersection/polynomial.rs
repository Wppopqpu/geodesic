use crate::ComplexCoordinate;

pub(super) type Polynomial = Vec<ComplexCoordinate>;

pub(super) fn poly_zero() -> Polynomial {
    Vec::new()
}

pub(super) fn poly_linear(constant: ComplexCoordinate, linear: ComplexCoordinate) -> Polynomial {
    vec![constant, linear]
}

fn poly_trim(mut polynomial: Polynomial) -> Polynomial {
    while polynomial.last().is_some_and(|value| value.norm() == 0.0) {
        polynomial.pop();
    }
    polynomial
}

pub(super) fn poly_add(left: &Polynomial, right: &Polynomial) -> Polynomial {
    let length = left.len().max(right.len());
    let mut sum = Vec::with_capacity(length);
    for index in 0..length {
        let value = left.get(index).copied().unwrap_or_default()
            + right.get(index).copied().unwrap_or_default();
        sum.push(value);
    }
    poly_trim(sum)
}

pub(super) fn poly_scale(polynomial: &Polynomial, factor: ComplexCoordinate) -> Polynomial {
    poly_trim(polynomial.iter().map(|value| value * factor).collect())
}

pub(super) fn poly_mul(left: &Polynomial, right: &Polynomial) -> Polynomial {
    if left.is_empty() || right.is_empty() {
        return poly_zero();
    }
    let mut product = vec![ComplexCoordinate::new(0.0, 0.0); left.len() + right.len() - 1];
    for (left_index, left_value) in left.iter().enumerate() {
        for (right_index, right_value) in right.iter().enumerate() {
            product[left_index + right_index] += left_value * right_value;
        }
    }
    poly_trim(product)
}

pub(super) fn poly_eval(polynomial: &Polynomial, value: ComplexCoordinate) -> ComplexCoordinate {
    polynomial
        .iter()
        .rev()
        .fold(ComplexCoordinate::new(0.0, 0.0), |result, coefficient| {
            result * value + coefficient
        })
}

pub(super) fn conic_pair_poly(
    matrix: [[ComplexCoordinate; 3]; 3],
    point: [ComplexCoordinate; 3],
    direction: &[Polynomial; 3],
) -> Polynomial {
    let mut result = poly_zero();
    for row in 0..3 {
        for column in 0..3 {
            let factor = point[row] * matrix[row][column];
            if factor.norm() == 0.0 {
                continue;
            }
            result = poly_add(&result, &poly_scale(&direction[column], factor));
        }
    }
    result
}

pub(super) fn conic_direction_poly(
    matrix: [[ComplexCoordinate; 3]; 3],
    direction: &[Polynomial; 3],
) -> Polynomial {
    let mut result = poly_zero();
    for row in 0..3 {
        for column in 0..3 {
            let factor = matrix[row][column];
            if factor.norm() == 0.0 {
                continue;
            }
            result = poly_add(
                &result,
                &poly_scale(&poly_mul(&direction[row], &direction[column]), factor),
            );
        }
    }
    result
}

/// Roots of a polynomial given by low-to-high coefficients.
///
/// Repeated roots are removed through a numeric square-free factorization
/// before iteration, which keeps tangential intersections accurate.
pub(super) fn polynomial_roots(coefficients: &Polynomial) -> Vec<ComplexCoordinate> {
    let scale = coefficients
        .iter()
        .map(|value| value.norm())
        .fold(0.0_f64, f64::max);
    if scale == 0.0 {
        return Vec::new();
    }
    let mut coefficients = coefficients.clone();
    while coefficients.len() > 1
        && coefficients
            .last()
            .is_some_and(|value| value.norm() <= polynomial_tolerance(scale))
    {
        coefficients.pop();
    }
    if coefficients.len() <= 1 {
        return Vec::new();
    }
    let derivative = poly_derivative(&coefficients);
    let gcd = polynomial_gcd(&coefficients, &derivative);
    let square_free = if gcd.len() > 1 {
        poly_divmod(&coefficients, &gcd).0
    } else {
        coefficients.clone()
    };
    durand_kerner(&square_free)
}

fn poly_derivative(polynomial: &Polynomial) -> Polynomial {
    if polynomial.len() <= 1 {
        return poly_zero();
    }
    poly_trim(
        polynomial
            .iter()
            .enumerate()
            .skip(1)
            .map(|(index, value)| {
                *value
                    * ComplexCoordinate::from(f64::from(u32::try_from(index).unwrap_or(u32::MAX)))
            })
            .collect(),
    )
}

fn poly_divmod(dividend: &Polynomial, divisor: &Polynomial) -> (Polynomial, Polynomial) {
    let Some(leading) = divisor.last().copied() else {
        return (poly_zero(), dividend.clone());
    };
    // Coefficients are compared relative to the input scale: a conic
    // normalized so that its constant term is one produces quartics whose
    // coefficients can all be far below the geometric precision, and an
    // absolute trim would discard meaningful remainder terms.
    let scale = dividend
        .iter()
        .chain(divisor)
        .map(|value| value.norm())
        .fold(0.0_f64, f64::max);
    let tolerance = polynomial_tolerance(scale);
    let mut remainder = dividend.clone();
    let mut quotient =
        vec![ComplexCoordinate::new(0.0, 0.0); dividend.len().saturating_sub(divisor.len() - 1)];
    while remainder.len() >= divisor.len() {
        let offset = remainder.len() - divisor.len();
        let factor = remainder[remainder.len() - 1] / leading;
        quotient[offset] = factor;
        for (index, value) in divisor.iter().enumerate() {
            remainder[index + offset] -= factor * value;
        }
        while remainder
            .last()
            .is_some_and(|value| value.norm() <= tolerance)
        {
            remainder.pop();
        }
    }
    (poly_trim(quotient), remainder)
}

fn polynomial_gcd(left: &Polynomial, right: &Polynomial) -> Polynomial {
    let mut left = left.clone();
    let mut right = right.clone();
    while !right.is_empty() {
        let scale = left
            .iter()
            .chain(&right)
            .map(|value| value.norm())
            .fold(0.0_f64, f64::max);
        let (_, remainder) = poly_divmod(&left, &right);
        if remainder
            .iter()
            .map(|value| value.norm())
            .fold(0.0_f64, f64::max)
            <= polynomial_tolerance(scale)
        {
            break;
        }
        left = right;
        right = remainder;
    }
    match right.last().copied() {
        Some(leading) if leading.norm() > 0.0 => {
            right.iter().map(|value| *value / leading).collect()
        }
        _ => vec![ComplexCoordinate::new(1.0, 0.0)],
    }
}

fn polynomial_tolerance(scale: f64) -> f64 {
    64.0 * f64::EPSILON * scale
}

fn durand_kerner(coefficients: &Polynomial) -> Vec<ComplexCoordinate> {
    let degree = coefficients.len() - 1;
    if degree == 0 {
        return Vec::new();
    }
    let leading = coefficients[degree];
    let monic: Vec<_> = coefficients.iter().map(|value| value / leading).collect();
    if degree == 1 {
        return vec![-monic[0]];
    }
    let radius = 1.0
        + monic[..degree]
            .iter()
            .map(|value| value.norm())
            .fold(0.0_f64, f64::max);
    let mut roots = initial_roots(degree, radius);
    for _ in 0..200 {
        let max_delta = durand_kerner_step(&monic, &mut roots);
        if max_delta <= 1e-14 * radius.max(1.0) {
            break;
        }
    }
    roots
}

/// Seeds the roots on a spiral inside the Cauchy radius.
fn initial_roots(degree: usize, radius: f64) -> Vec<ComplexCoordinate> {
    let seed = ComplexCoordinate::new(0.4, 0.9);
    let mut roots = Vec::with_capacity(degree);
    let mut power = ComplexCoordinate::new(1.0, 0.0);
    for _ in 0..degree {
        roots.push(power * radius);
        power *= seed;
    }
    roots
}

/// Performs one Durand-Kerner update and returns the largest step.
fn durand_kerner_step(monic: &Polynomial, roots: &mut [ComplexCoordinate]) -> f64 {
    let mut max_delta = 0.0_f64;
    for index in 0..roots.len() {
        let value = poly_eval(monic, roots[index]);
        let mut denominator = ComplexCoordinate::new(1.0, 0.0);
        for other in 0..roots.len() {
            if other != index {
                denominator *= roots[index] - roots[other];
            }
        }
        if denominator.norm() == 0.0 {
            continue;
        }
        let delta = value / denominator;
        roots[index] -= delta;
        max_delta = max_delta.max(delta.norm());
    }
    max_delta
}
