//! Exact intersections of straight loci and conics in the complex projective plane.
//!
//! These low-level solvers return deterministic, deduplicated solutions.
//! The construction layer tracks branch identities separately and can request
//! intersection multiplicities.

use super::ComplexProjectiveConic;
use super::object::determinant3;
use crate::{
    ComplexCoordinate, ProjectiveError, ProjectiveLine, ProjectivePoint, STANDARD_PRECISION,
};

mod polynomial;
use polynomial::{
    Polynomial, conic_direction_poly, conic_pair_poly, poly_add, poly_eval, poly_linear, poly_mul,
    poly_scale, poly_zero, polynomial_roots,
};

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
    if let Some(circle) = conic.circle {
        let local_line = circle_local_line(line, circle)?;
        let local_circle =
            ComplexProjectiveConic::circle(0.0.into(), 0.0.into(), circle.radius_squared);
        return line_conic_inner(local_line, local_circle)?
            .into_iter()
            .map(|point| translate_circle_point(point, circle))
            .collect();
    }
    line_conic_inner(line, conic)
}

fn line_conic_inner(
    line: ProjectiveLine,
    conic: ComplexProjectiveConic,
) -> Result<Vec<ProjectivePoint>, ProjectiveError> {
    let (point, direction) = line_frame(line);
    let (value, slope, curvature) = conic_pair_values(conic, point, direction);
    let tolerances = conic_pair_tolerances(conic, point, direction);
    let parameters = solve_quadratic(curvature, slope, value, tolerances)?;
    let mut points: Vec<_> = parameters
        .into_iter()
        .filter_map(|parameter| {
            ProjectivePoint::new(
                point[0] + parameter * direction[0],
                point[1] + parameter * direction[1],
                point[2] + parameter * direction[2],
            )
            .ok()
        })
        .collect();
    // An isotropic direction makes the quadratic linear: the second
    // intersection is the direction's point at infinity.
    if curvature.norm() <= tolerances[2]
        && slope.norm() > tolerances[1]
        && let Ok(infinity) = ProjectivePoint::new(direction[0], direction[1], direction[2])
        && !points
            .iter()
            .any(|existing| existing.is_equivalent_to(infinity))
    {
        points.push(infinity);
    }
    // When the linear term also vanishes, a non-zero constant means that
    // the direction at infinity is a double intersection.
    if curvature.norm() <= tolerances[2]
        && slope.norm() <= tolerances[1]
        && value.norm() > tolerances[0]
        && let Ok(infinity) = ProjectivePoint::new(direction[0], direction[1], direction[2])
        && !points
            .iter()
            .any(|existing| existing.is_equivalent_to(infinity))
    {
        points.push(infinity);
    }
    Ok(points)
}

/// Returns line-conic intersections with their projective intersection multiplicity.
pub(super) fn line_conic_with_multiplicity(
    line: ProjectiveLine,
    conic: ComplexProjectiveConic,
) -> Result<Vec<(ProjectivePoint, usize)>, ProjectiveError> {
    if let Some(circle) = conic.circle {
        let local_line = circle_local_line(line, circle)?;
        let local_circle =
            ComplexProjectiveConic::circle(0.0.into(), 0.0.into(), circle.radius_squared);
        return line_conic_with_multiplicity_inner(local_line, local_circle)?
            .into_iter()
            .map(|(point, count)| Ok((translate_circle_point(point, circle)?, count)))
            .collect();
    }
    line_conic_with_multiplicity_inner(line, conic)
}

fn line_conic_with_multiplicity_inner(
    line: ProjectiveLine,
    conic: ComplexProjectiveConic,
) -> Result<Vec<(ProjectivePoint, usize)>, ProjectiveError> {
    let mut points = line_conic_inner(line, conic)?;
    if points.is_empty() {
        let (point, direction) = line_frame(line);
        let (value, slope, curvature) = conic_pair_values(conic, point, direction);
        let tolerances = conic_pair_tolerances(conic, point, direction);
        if curvature.norm() <= tolerances[2]
            && slope.norm() <= tolerances[1]
            && value.norm() > tolerances[0]
        {
            points.push(ProjectivePoint::new(
                direction[0],
                direction[1],
                direction[2],
            )?);
        }
    }
    if points.is_empty() {
        return Err(ProjectiveError::UnreliableConicIntersection);
    }
    let multiplicity = if points.len() == 1 { 2 } else { 1 };
    Ok(points
        .into_iter()
        .map(|point| (point, multiplicity))
        .collect())
}

fn circle_local_line(
    line: ProjectiveLine,
    circle: super::object::CircleParameters,
) -> Result<ProjectiveLine, ProjectiveError> {
    let [a, b, c] = line.coefficients();
    ProjectiveLine::new(a, b, c + a * circle.center_x + b * circle.center_y)
}

fn translate_circle_point(
    point: ProjectivePoint,
    circle: super::object::CircleParameters,
) -> Result<ProjectivePoint, ProjectiveError> {
    let [x, y, z] = point.coordinates();
    ProjectivePoint::new(x + circle.center_x * z, y + circle.center_y * z, z)
}

/// Returns conic-conic intersections with their local intersection multiplicity.
pub(super) fn conic_conic_with_multiplicity(
    first: ComplexProjectiveConic,
    second: ComplexProjectiveConic,
) -> Result<Vec<(ProjectivePoint, usize)>, ProjectiveError> {
    if let (Some(first_circle), Some(second_circle)) = (first.circle, second.circle) {
        let origin = ComplexCoordinate::new(0.0, 0.0);
        let local_first =
            ComplexProjectiveConic::circle(origin, origin, first_circle.radius_squared);
        let local_second = ComplexProjectiveConic::circle(
            second_circle.center_x - first_circle.center_x,
            second_circle.center_y - first_circle.center_y,
            second_circle.radius_squared,
        );
        return conic_conic_with_multiplicity_inner(local_first, local_second)?
            .into_iter()
            .map(|(point, count)| Ok((translate_circle_point(point, first_circle)?, count)))
            .collect();
    }
    let mixed = mixed_circle_and_conic(first, second);
    if let Some((circle, conic)) = mixed {
        check_mixed_conic_condition(circle, conic)?;
    }
    let points = conic_conic_with_multiplicity_inner(first, second)?;
    if let Some((circle, conic)) = mixed
        && points
            .iter()
            .any(|(point, _)| !mixed_root_is_incident(circle, conic, *point))
    {
        return Err(ProjectiveError::UnreliableConicIntersection);
    }
    Ok(points)
}

#[allow(
    clippy::many_single_char_names,
    reason = "The names match the standard homogeneous conic equation."
)]
fn mixed_root_is_incident(
    circle: ComplexProjectiveConic,
    conic: ComplexProjectiveConic,
    point: ProjectivePoint,
) -> bool {
    if !circle.is_incident_with(point) {
        return false;
    }
    let Some([x, y, z]) = point.normalized_coordinates() else {
        return false;
    };
    let [a, b, c, d, e, f] = conic.coefficients();
    let terms = [
        a * x * x,
        b * x * y,
        c * y * y,
        d * x * z,
        e * y * z,
        f * z * z,
    ];
    let scale = terms.iter().map(|term| term.norm()).sum::<f64>();
    let residual: ComplexCoordinate = terms.into_iter().sum();
    scale.is_finite() && residual.norm() <= STANDARD_PRECISION * scale
}

fn mixed_circle_and_conic(
    first: ComplexProjectiveConic,
    second: ComplexProjectiveConic,
) -> Option<(ComplexProjectiveConic, ComplexProjectiveConic)> {
    match (first.circle, second.circle) {
        (Some(_), None) => Some((first, second)),
        (None, Some(_)) => Some((second, first)),
        _ => None,
    }
}

/// Rejects a mixed pair when translating the general conic to the circle's
/// center may lose more than the local intersection tolerance.
#[allow(
    clippy::many_single_char_names,
    reason = "The names match the standard homogeneous conic equation."
)]
fn check_mixed_conic_condition(
    circle: ComplexProjectiveConic,
    conic: ComplexProjectiveConic,
) -> Result<(), ProjectiveError> {
    let Some(circle) = circle.circle else {
        return Err(ProjectiveError::UnreliableConicIntersection);
    };
    let [a, b, c, d, e, f] = conic.coefficients();
    let (x, y) = (circle.center_x, circle.center_y);
    let roundoff = 64.0
        * f64::EPSILON
        * [a * x * x, b * x * y, c * y * y, d * x, e * y, f]
            .iter()
            .map(|term| term.norm())
            .sum::<f64>();
    let radius = circle.radius_squared.norm().sqrt().max(1.0);
    let quadratic = a.norm().max(b.norm()).max(c.norm()) * radius * radius;
    let linear = (2.0 * a * x + b * y + d)
        .norm()
        .max((b * x + 2.0 * c * y + e).norm())
        * radius;
    let local_scale = quadratic.max(linear);
    if !roundoff.is_finite()
        || !local_scale.is_finite()
        || local_scale == 0.0
        || roundoff > STANDARD_PRECISION * local_scale
    {
        Err(ProjectiveError::UnreliableConicIntersection)
    } else {
        Ok(())
    }
}

fn conic_conic_with_multiplicity_inner(
    first: ComplexProjectiveConic,
    second: ComplexProjectiveConic,
) -> Result<Vec<(ProjectivePoint, usize)>, ProjectiveError> {
    if same_conic(first, second) {
        return Err(ProjectiveError::NonUniqueIntersection);
    }
    if let Some(lines) = factor_degenerate(first) {
        return component_intersections(&lines, second);
    }
    if let Some(lines) = factor_degenerate(second) {
        return component_intersections(&lines, first);
    }
    conic_conic_inner(first, second)?
        .into_iter()
        .map(|point| {
            Ok((
                point,
                smooth_intersection_multiplicity(first, second, point)?,
            ))
        })
        .collect()
}

fn component_intersections(
    lines: &[ProjectiveLine],
    conic: ComplexProjectiveConic,
) -> Result<Vec<(ProjectivePoint, usize)>, ProjectiveError> {
    let mut result: Vec<(ProjectivePoint, usize)> = Vec::new();
    let component_multiplicity = if lines.len() == 1 { 2 } else { 1 };
    for line in lines {
        for (point, multiplicity) in line_conic_with_multiplicity(*line, conic)? {
            if let Some((_, existing)) = result
                .iter_mut()
                .find(|(other, _)| other.is_equivalent_to(point))
            {
                *existing += multiplicity * component_multiplicity;
            } else {
                result.push((point, multiplicity * component_multiplicity));
            }
        }
    }
    Ok(result)
}

/// Expands the second conic along a local parameter of the first through order four.
fn smooth_intersection_multiplicity(
    first: ComplexProjectiveConic,
    second: ComplexProjectiveConic,
    point: ProjectivePoint,
) -> Result<usize, ProjectiveError> {
    let point = point
        .normalized_coordinates()
        .ok_or(ProjectiveError::ZeroCoordinates)?;
    let pivot = (0..3)
        .max_by(|left, right| point[*left].norm().total_cmp(&point[*right].norm()))
        .ok_or(ProjectiveError::ZeroCoordinates)?;
    let axes: Vec<_> = (0..3).filter(|index| *index != pivot).collect();
    let first_matrix = normalized_conic_matrix(first)?;
    let second_matrix = normalized_conic_matrix(second)?;
    let mut u = [ComplexCoordinate::new(0.0, 0.0); 3];
    let mut v = u;
    u[axes[0]] = 1.0.into();
    v[axes[1]] = 1.0.into();
    if conic_matrix_value(first_matrix, point, u).norm()
        > conic_matrix_value(first_matrix, point, v).norm()
    {
        std::mem::swap(&mut u, &mut v);
    }
    let first = local_conic_expansion(first_matrix, point, u, v);
    let second = local_conic_expansion(second_matrix, point, u, v);
    local_intersection_order(first, second)
}

fn normalized_conic_matrix(
    conic: ComplexProjectiveConic,
) -> Result<[[ComplexCoordinate; 3]; 3], ProjectiveError> {
    let matrix = symmetric_matrix(conic.coefficients());
    let scale = matrix
        .iter()
        .flatten()
        .map(|value| value.norm())
        .fold(0.0_f64, f64::max);
    if scale == 0.0 {
        return Err(ProjectiveError::NonUniqueIntersection);
    }
    Ok(matrix.map(|row| row.map(|value| value / scale)))
}

fn local_conic_expansion(
    matrix: [[ComplexCoordinate; 3]; 3],
    point: Homogeneous,
    u: Homogeneous,
    v: Homogeneous,
) -> [ComplexCoordinate; 5] {
    [
        2.0 * conic_matrix_value(matrix, point, u),
        2.0 * conic_matrix_value(matrix, point, v),
        conic_matrix_value(matrix, u, u),
        2.0 * conic_matrix_value(matrix, u, v),
        conic_matrix_value(matrix, v, v),
    ]
}

fn local_intersection_order(
    first: [ComplexCoordinate; 5],
    second: [ComplexCoordinate; 5],
) -> Result<usize, ProjectiveError> {
    let [
        tangent_gradient,
        transverse_gradient,
        curvature,
        mixed_term,
        transverse_square,
    ] = first;
    if transverse_gradient.norm() <= STANDARD_PRECISION {
        return Err(ProjectiveError::UnsupportedConicIntersection);
    }
    let mut series = [ComplexCoordinate::new(0.0, 0.0); 5];
    for order in 1..=4 {
        let square: ComplexCoordinate = (1..order).map(|i| series[i] * series[order - i]).sum();
        let linear = if order == 1 {
            tangent_gradient
        } else {
            0.0.into()
        };
        let quadratic = if order == 2 { curvature } else { 0.0.into() };
        series[order] =
            -(linear + quadratic + mixed_term * series[order - 1] + transverse_square * square)
                / transverse_gradient;
        if local_expansion_coefficient(second, &series, order).norm() > STANDARD_PRECISION {
            return Ok(order);
        }
    }
    Err(ProjectiveError::NonUniqueIntersection)
}

fn local_expansion_coefficient(
    [
        tangent_gradient,
        transverse_gradient,
        curvature,
        mixed_term,
        transverse_square,
    ]: [ComplexCoordinate; 5],
    series: &[ComplexCoordinate; 5],
    order: usize,
) -> ComplexCoordinate {
    let square: ComplexCoordinate = (1..order).map(|i| series[i] * series[order - i]).sum();
    let linear = if order == 1 {
        tangent_gradient
    } else {
        0.0.into()
    };
    let quadratic = if order == 2 { curvature } else { 0.0.into() };
    linear
        + transverse_gradient * series[order]
        + quadratic
        + mixed_term * series[order - 1]
        + transverse_square * square
}

/// Returns the points shared by two conics in canonical order.
///
/// The first conic is rationally parameterized from one of its points and the
/// second is substituted into that parameterization, giving a quartic in the
/// parameter. Points are deduplicated and ordered with real points first, then
/// lexicographically by their phase-normalized homogeneous coordinates. The
/// order is deterministic but may change when two intersection points coalesce.
///
/// # Errors
///
/// Returns [`ProjectiveError::NonUniqueIntersection`] when the conics share a
/// component, and [`ProjectiveError::UnreliableConicIntersection`] when a
/// parameterization or its computed candidates cannot be trusted.
pub(super) fn conic_conic(
    first: ComplexProjectiveConic,
    second: ComplexProjectiveConic,
) -> Result<Vec<ProjectivePoint>, ProjectiveError> {
    if first.circle.is_some() && second.circle.is_some() {
        let mut points: Vec<_> = conic_conic_with_multiplicity(first, second)?
            .into_iter()
            .map(|(point, _)| point)
            .collect();
        points.sort_by(compare_points);
        return Ok(points);
    }
    let mixed = mixed_circle_and_conic(first, second);
    if let Some((circle, conic)) = mixed {
        check_mixed_conic_condition(circle, conic)?;
    }
    let points = conic_conic_inner(first, second)?;
    if let Some((circle, conic)) = mixed
        && points
            .iter()
            .any(|point| !mixed_root_is_incident(circle, conic, *point))
    {
        return Err(ProjectiveError::UnreliableConicIntersection);
    }
    Ok(points)
}

fn conic_conic_inner(
    first: ComplexProjectiveConic,
    second: ComplexProjectiveConic,
) -> Result<Vec<ProjectivePoint>, ProjectiveError> {
    if same_conic(first, second) {
        return Err(ProjectiveError::NonUniqueIntersection);
    }
    if let Some(lines) = factor_degenerate(first) {
        return intersect_lines_with_conic(&lines, second);
    }
    if let Some(lines) = factor_degenerate(second) {
        return intersect_lines_with_conic(&lines, first);
    }
    let first_matrix = symmetric_matrix(first.coefficients());
    let second_matrix = symmetric_matrix(second.coefficients());
    let anchor = point_on_conic(first)?;
    let (line_zero, line_one) = two_lines_through(anchor)?;
    let (direction, line_coefficients) = pencil_polynomials(line_zero, line_one);
    let quartic = intersection_quartic(first_matrix, second_matrix, anchor, &direction);
    if quartic.is_empty() {
        return Err(ProjectiveError::UnreliableConicIntersection);
    }
    let roots = polynomial_roots(&quartic);
    let mut points = Vec::new();
    collect_parameter_intersections(
        &roots,
        &line_coefficients,
        first,
        second,
        anchor,
        &mut points,
    )?;
    collect_second_intersections(line_one, first, second, anchor, &mut points)?;
    if first.is_incident_with(anchor) && second.is_incident_with(anchor) {
        push_unique(&mut points, anchor);
    }
    if points.is_empty() {
        return Err(ProjectiveError::UnreliableConicIntersection);
    }
    points.sort_by(compare_points);
    Ok(points)
}

/// Returns the degree-one polynomials along a line pencil and the lines
/// themselves, both parameterized by the pencil coordinate.
fn pencil_polynomials(
    line_zero: ProjectiveLine,
    line_one: ProjectiveLine,
) -> ([Polynomial; 3], [Polynomial; 3]) {
    let zero = line_zero.coefficients();
    let one = line_one.coefficients();
    let direction = [
        poly_linear(zero[1], one[1]),
        poly_linear(-zero[0], -one[0]),
        poly_zero(),
    ];
    let line = [
        poly_linear(zero[0], one[0]),
        poly_linear(zero[1], one[1]),
        poly_linear(zero[2], one[2]),
    ];
    (direction, line)
}

/// Substitutes the pencil parameterization into both conics and returns the
/// quartic whose roots are the intersection parameters.
fn intersection_quartic(
    first_matrix: [[ComplexCoordinate; 3]; 3],
    second_matrix: [[ComplexCoordinate; 3]; 3],
    anchor: ProjectivePoint,
    direction: &[Polynomial; 3],
) -> Polynomial {
    let anchor = anchor.coordinates();
    let first_linear = conic_pair_poly(first_matrix, anchor, direction);
    let first_quadratic = conic_direction_poly(first_matrix, direction);
    let second_linear = conic_pair_poly(second_matrix, anchor, direction);
    let second_quadratic = conic_direction_poly(second_matrix, direction);
    let second_value = conic_matrix_value(second_matrix, anchor, anchor);
    let constant = poly_scale(&poly_mul(&first_quadratic, &first_quadratic), second_value);
    let linear = poly_scale(
        &poly_mul(&poly_mul(&first_linear, &second_linear), &first_quadratic),
        ComplexCoordinate::new(-4.0, 0.0),
    );
    let quadratic = poly_scale(
        &poly_mul(&poly_mul(&first_linear, &first_linear), &second_quadratic),
        4.0.into(),
    );
    poly_add(&poly_add(&constant, &linear), &quadratic)
}

/// Adds the second intersections found at each pencil parameter.
fn collect_parameter_intersections(
    roots: &[ComplexCoordinate],
    line_coefficients: &[Polynomial; 3],
    first: ComplexProjectiveConic,
    second: ComplexProjectiveConic,
    anchor: ProjectivePoint,
    points: &mut Vec<ProjectivePoint>,
) -> Result<(), ProjectiveError> {
    let mut found = false;
    for root in roots {
        let coefficients = [
            poly_eval(&line_coefficients[0], *root),
            poly_eval(&line_coefficients[1], *root),
            poly_eval(&line_coefficients[2], *root),
        ];
        let Ok(line) = ProjectiveLine::new(coefficients[0], coefficients[1], coefficients[2])
        else {
            continue;
        };
        found |= collect_second_intersections(line, first, second, anchor, points)?;
    }
    if !roots.is_empty() && !found {
        return Err(ProjectiveError::UnreliableConicIntersection);
    }
    Ok(())
}

/// Intersects each line component with a conic, deduplicating the result.
fn intersect_lines_with_conic(
    lines: &[ProjectiveLine],
    conic: ComplexProjectiveConic,
) -> Result<Vec<ProjectivePoint>, ProjectiveError> {
    let mut points = Vec::new();
    for line in lines {
        for point in line_conic(*line, conic)? {
            push_unique(&mut points, point);
        }
    }
    points.sort_by(compare_points);
    Ok(points)
}

/// Factors a singular conic into its one or two projective line components.
fn factor_degenerate(conic: ComplexProjectiveConic) -> Option<Vec<ProjectiveLine>> {
    let matrix = symmetric_matrix(conic.coefficients());
    let normalized = normalized_singular_matrix(matrix)?;
    let crosses = [
        cross(normalized[0], normalized[1]),
        cross(normalized[0], normalized[2]),
        cross(normalized[1], normalized[2]),
    ];
    if crosses
        .iter()
        .flatten()
        .all(|value| value.norm() <= STANDARD_PRECISION)
    {
        return repeated_line(&normalized).map(|line| vec![line]);
    }
    let first = tangent_line(&normalized, conic)?;
    let second = conjugate_line(normalized, first)?;
    Some(vec![first, second])
}

/// Normalizes a singular conic matrix, or returns `None` when it has no scale
/// or is not singular.
fn normalized_singular_matrix(
    matrix: [[ComplexCoordinate; 3]; 3],
) -> Option<[[ComplexCoordinate; 3]; 3]> {
    let scale = matrix
        .iter()
        .flatten()
        .map(|value| value.norm())
        .fold(0.0_f64, f64::max);
    if scale == 0.0 {
        return None;
    }
    let normalized = matrix.map(|row| row.map(|value| value / scale));
    if determinant3(normalized).norm() > STANDARD_PRECISION {
        return None;
    }
    Some(normalized)
}

/// Picks the dominant row of a rank-one matrix as its repeated line.
fn repeated_line(matrix: &[[ComplexCoordinate; 3]; 3]) -> Option<ProjectiveLine> {
    let row = matrix.iter().max_by(|left, right| {
        left.iter()
            .map(|value| value.norm())
            .fold(0.0_f64, f64::max)
            .total_cmp(
                &right
                    .iter()
                    .map(|value| value.norm())
                    .fold(0.0_f64, f64::max),
            )
    })?;
    ProjectiveLine::new(row[0], row[1], row[2]).ok()
}

/// Returns the tangent line at a smooth point of the conic.
fn tangent_line(
    matrix: &[[ComplexCoordinate; 3]; 3],
    conic: ComplexProjectiveConic,
) -> Option<ProjectiveLine> {
    let smooth = point_on_conic(conic).ok()?;
    let tangent = normal_times_point(matrix, smooth.coordinates());
    ProjectiveLine::new(tangent[0], tangent[1], tangent[2]).ok()
}

/// Returns the other line component through the first one's tangent system.
fn conjugate_line(
    matrix: [[ComplexCoordinate; 3]; 3],
    first: ProjectiveLine,
) -> Option<ProjectiveLine> {
    let first_coefficients = first.coefficients();
    let mut system = [[ComplexCoordinate::new(0.0, 0.0); 3]; 3];
    let mut right = [ComplexCoordinate::new(0.0, 0.0); 3];
    for index in 0..3 {
        let (sample, dot) = non_orthogonal_sample(first_coefficients, index)?;
        system[index] = sample;
        right[index] = conic_matrix_value(matrix, sample, sample) / dot;
    }
    let second = solve3(system, right)?;
    ProjectiveLine::new(second[0], second[1], second[2]).ok()
}

/// Returns a sample vector not orthogonal to `coefficients` and its dot
/// product with them.
fn non_orthogonal_sample(
    coefficients: [ComplexCoordinate; 3],
    index: usize,
) -> Option<([ComplexCoordinate; 3], ComplexCoordinate)> {
    let mut sample = [ComplexCoordinate::new(0.0, 0.0); 3];
    sample[index] = ComplexCoordinate::new(1.0, 0.0);
    let mut dot = coefficients
        .iter()
        .zip(sample)
        .map(|(coefficient, value)| coefficient * value)
        .sum::<ComplexCoordinate>();
    if dot.norm() <= STANDARD_PRECISION {
        let self_dot = coefficients
            .iter()
            .map(|value| value * value)
            .sum::<ComplexCoordinate>();
        if self_dot.norm() > STANDARD_PRECISION {
            for (value, coefficient) in sample.iter_mut().zip(coefficients) {
                *value += coefficient;
            }
            dot = self_dot;
        } else {
            let alternative = (0..3).find(|alternative| {
                *alternative != index && coefficients[*alternative].norm() > STANDARD_PRECISION
            })?;
            sample[alternative] += ComplexCoordinate::new(1.0, 0.0);
            dot = coefficients[alternative];
        }
    }
    if dot.norm() <= STANDARD_PRECISION {
        return None;
    }
    Some((sample, dot))
}

fn cross(left: [ComplexCoordinate; 3], right: [ComplexCoordinate; 3]) -> [ComplexCoordinate; 3] {
    [
        left[1] * right[2] - left[2] * right[1],
        left[2] * right[0] - left[0] * right[2],
        left[0] * right[1] - left[1] * right[0],
    ]
}

fn normal_times_point(
    matrix: &[[ComplexCoordinate; 3]; 3],
    point: [ComplexCoordinate; 3],
) -> [ComplexCoordinate; 3] {
    let mut result = [ComplexCoordinate::new(0.0, 0.0); 3];
    for (row, value) in result.iter_mut().enumerate() {
        for (column, coordinate) in point.iter().enumerate() {
            *value += matrix[row][column] * coordinate;
        }
    }
    result
}

/// Solves a complex `3 × 3` linear system by Gaussian elimination.
#[allow(
    clippy::needless_range_loop,
    reason = "Elimination mutates one row while reading the pivot row."
)]
fn solve3(
    mut matrix: [[ComplexCoordinate; 3]; 3],
    mut right: [ComplexCoordinate; 3],
) -> Option<[ComplexCoordinate; 3]> {
    for column in 0..3 {
        let pivot = (column..3).max_by(|left, right_index| {
            matrix[*left][column]
                .norm()
                .total_cmp(&matrix[*right_index][column].norm())
        })?;
        if matrix[pivot][column].norm() <= STANDARD_PRECISION {
            return None;
        }
        matrix.swap(column, pivot);
        right.swap(column, pivot);
        let divisor = matrix[column][column];
        for index in column..3 {
            matrix[column][index] /= divisor;
        }
        right[column] /= divisor;
        for row in 0..3 {
            if row == column {
                continue;
            }
            let factor = matrix[row][column];
            for index in column..3 {
                matrix[row][index] -= factor * matrix[column][index];
            }
            right[row] -= factor * right[column];
        }
    }
    Some(right)
}

/// Whether two conics have proportional coefficient vectors.
fn same_conic(first: ComplexProjectiveConic, second: ComplexProjectiveConic) -> bool {
    let left = first.coefficients();
    let right = second.coefficients();
    let scale = left
        .iter()
        .map(|value| value.norm())
        .fold(0.0_f64, f64::max)
        .max(1.0);
    let Some((pivot, value)) = right
        .iter()
        .copied()
        .enumerate()
        .max_by(|left, right| left.1.norm().total_cmp(&right.1.norm()))
    else {
        return false;
    };
    if value.norm() == 0.0 {
        return false;
    }
    let factor = left[pivot] / value;
    left.iter()
        .zip(right)
        .all(|(left, right)| (left - factor * right).norm() <= STANDARD_PRECISION * scale)
}

#[allow(
    clippy::many_single_char_names,
    reason = "The names mirror the homogeneous conic coefficients."
)]
fn symmetric_matrix(coefficients: [ComplexCoordinate; 6]) -> [[ComplexCoordinate; 3]; 3] {
    let [a, b, c, d, e, f] = coefficients;
    let half = ComplexCoordinate::new(0.5, 0.0);
    [
        [a, half * b, half * d],
        [half * b, c, half * e],
        [half * d, half * e, f],
    ]
}

fn conic_matrix_value(
    matrix: [[ComplexCoordinate; 3]; 3],
    left: [ComplexCoordinate; 3],
    right: [ComplexCoordinate; 3],
) -> ComplexCoordinate {
    let mut value = ComplexCoordinate::new(0.0, 0.0);
    for row in 0..3 {
        for column in 0..3 {
            value += left[row] * matrix[row][column] * right[column];
        }
    }
    value
}

/// A smooth point of the conic when one is reachable, preferring renderable
/// points.
pub(super) fn point_on_conic(
    conic: ComplexProjectiveConic,
) -> Result<ProjectivePoint, ProjectiveError> {
    let matrix = symmetric_matrix(conic.coefficients());
    let mut best: Option<(usize, ProjectivePoint)> = None;
    for line in [
        ProjectiveLine::new(1.0.into(), 0.0.into(), 0.0.into()),
        ProjectiveLine::new(0.0.into(), 1.0.into(), 0.0.into()),
        ProjectiveLine::new(0.0.into(), 0.0.into(), 1.0.into()),
        ProjectiveLine::new(1.0.into(), 0.0.into(), (-1.0).into()),
        ProjectiveLine::new(0.0.into(), 1.0.into(), (-1.0).into()),
        ProjectiveLine::new(1.0.into(), 1.0.into(), 0.0.into()),
    ] {
        let Ok(line) = line else {
            continue;
        };
        let Ok(points) = line_conic_with_multiplicity(line, conic) else {
            continue;
        };
        for (point, _) in points {
            let smooth = is_smooth(matrix, point);
            let renderable = matches!(point.renderability(), crate::Renderability::Renderable(_));
            let score = usize::from(smooth) * 2 + usize::from(renderable);
            if best.is_none_or(|(best_score, _)| score > best_score) {
                best = Some((score, point));
            }
        }
    }
    best.map(|(_, point)| point)
        .ok_or(ProjectiveError::NoIntersection)
}

/// Whether the conic gradient is non-zero at a point, which excludes a singular
/// point of a degenerate conic.
fn is_smooth(matrix: [[ComplexCoordinate; 3]; 3], point: ProjectivePoint) -> bool {
    let coordinates = point.coordinates();
    let mut gradient = [ComplexCoordinate::new(0.0, 0.0); 3];
    for row in 0..3 {
        for column in 0..3 {
            gradient[row] += matrix[row][column] * coordinates[column];
        }
    }
    gradient
        .iter()
        .any(|value| value.norm() > STANDARD_PRECISION)
}

/// Two distinct lines through a point.
pub(super) fn two_lines_through(
    point: ProjectivePoint,
) -> Result<(ProjectiveLine, ProjectiveLine), ProjectiveError> {
    let mut chosen: Option<ProjectiveLine> = None;
    for candidate in [
        ProjectivePoint::new(1.0.into(), 0.0.into(), 0.0.into()),
        ProjectivePoint::new(0.0.into(), 1.0.into(), 0.0.into()),
        ProjectivePoint::new(0.0.into(), 0.0.into(), 1.0.into()),
        ProjectivePoint::new(1.0.into(), 1.0.into(), 0.0.into()),
    ]
    .into_iter()
    .flatten()
    {
        if candidate.is_equivalent_to(point) {
            continue;
        }
        let Ok(line) = crate::projective::line_through(point, candidate) else {
            continue;
        };
        match chosen {
            None => chosen = Some(line),
            Some(first) if !same_line(first, line) => return Ok((first, line)),
            Some(_) => {}
        }
    }
    Err(ProjectiveError::NonUniqueIntersection)
}

#[allow(
    clippy::many_single_char_names,
    reason = "The names mirror the homogeneous line coefficients."
)]
fn same_line(first: ProjectiveLine, second: ProjectiveLine) -> bool {
    let [a, b, c] = first.coefficients();
    let [x, y, z] = second.coefficients();
    let cross = [b * z - c * y, c * x - a * z, a * y - b * x];
    cross.iter().all(|value| value.norm() <= STANDARD_PRECISION)
}

/// Adds the second intersection of `line` with `first` when it lies on `second`.
fn collect_second_intersections(
    line: ProjectiveLine,
    first: ComplexProjectiveConic,
    second: ComplexProjectiveConic,
    anchor: ProjectivePoint,
    points: &mut Vec<ProjectivePoint>,
) -> Result<bool, ProjectiveError> {
    let mut found = false;
    for (point, _) in line_conic_with_multiplicity(line, first)? {
        if point.is_equivalent_to(anchor) {
            if second.is_incident_with(point) {
                found = true;
            }
            continue;
        }
        if second.is_incident_with(point) {
            found = true;
            push_unique(points, point);
        }
    }
    Ok(found)
}

fn push_unique(points: &mut Vec<ProjectivePoint>, point: ProjectivePoint) {
    if !points
        .iter()
        .any(|existing| existing.is_equivalent_to(point))
    {
        points.push(point);
    }
}

/// Orders intersection points for canonical branch numbering.
///
/// Real points come first, including real points at infinity. Within each group
/// the order is lexicographic on phase-normalized coordinates. The order is
/// deterministic but can change even when all points remain distinct.
fn compare_points(left: &ProjectivePoint, right: &ProjectivePoint) -> std::cmp::Ordering {
    crate::projective::compare_points(left, right)
}

/// Whether phase-normalized homogeneous coordinates are real within the
/// standard tolerance.
#[cfg(test)]
fn is_real_point(point: ProjectivePoint) -> bool {
    point.normalized_coordinates().is_some_and(|coordinates| {
        coordinates
            .iter()
            .all(|value| value.im.abs() <= STANDARD_PRECISION)
    })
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
        let scale = a.norm().max(b.norm());
        [b / scale, -a / scale, zero]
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

#[allow(
    clippy::many_single_char_names,
    reason = "The coefficient names mirror the homogeneous conic equation."
)]
fn conic_pair_tolerances(
    conic: ComplexProjectiveConic,
    p: Homogeneous,
    q: Homogeneous,
) -> [f64; 3] {
    [(p, p), (p, q), (q, q)].map(|(left, right)| {
        let [a, b, c, d, e, f] = conic.coefficients().map(ComplexCoordinate::norm);
        let [lx, ly, lz] = left.map(ComplexCoordinate::norm);
        let [rx, ry, rz] = right.map(ComplexCoordinate::norm);
        let scale = a * lx * rx
            + 0.5 * b * (lx * ry + ly * rx)
            + c * ly * ry
            + 0.5 * d * (lx * rz + lz * rx)
            + 0.5 * e * (ly * rz + lz * ry)
            + f * lz * rz;
        quadratic_coefficient_tolerance(scale)
    })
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

fn quadratic_coefficient_tolerance(magnitude: f64) -> f64 {
    8.0 * f64::EPSILON * magnitude
}

/// Solves `u*t² + 2*v*t + w = 0` with the principal square root.
fn solve_quadratic(
    u: ComplexCoordinate,
    v: ComplexCoordinate,
    w: ComplexCoordinate,
    tolerances: [f64; 3],
) -> Result<Vec<ComplexCoordinate>, ProjectiveError> {
    if u.norm() <= tolerances[2] {
        if v.norm() <= tolerances[1] {
            return if w.norm() <= tolerances[0] {
                Err(ProjectiveError::NonUniqueIntersection)
            } else {
                Ok(Vec::new())
            };
        }
        return Ok(vec![-w / (2.0 * v)]);
    }
    let discriminant = v * v - u * w;
    let discriminant_scale = v.norm_sqr() + u.norm() * w.norm();
    if discriminant.norm() <= quadratic_coefficient_tolerance(discriminant_scale) {
        return Ok(vec![-v / u]);
    }
    let root = discriminant.sqrt();
    Ok(vec![(-v - root) / u, (-v + root) / u])
}

#[cfg(test)]
mod tests;
