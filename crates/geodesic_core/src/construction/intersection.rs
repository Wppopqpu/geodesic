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
/// component or cannot be parameterized, and
/// [`ProjectiveError::NoIntersection`] when no point of the first conic can be
/// found.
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
        return Err(ProjectiveError::NonUniqueIntersection);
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
        collect_second_intersections(line, first, second, anchor, points)?;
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
        let Ok(points) = line_conic(line, conic) else {
            continue;
        };
        for point in points {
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
) -> Result<(), ProjectiveError> {
    for point in line_conic(line, first)? {
        if point.is_equivalent_to(anchor) {
            continue;
        }
        if second.is_incident_with(point) {
            push_unique(points, point);
        }
    }
    Ok(())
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

type Polynomial = Vec<ComplexCoordinate>;

fn poly_zero() -> Polynomial {
    Vec::new()
}

fn poly_linear(constant: ComplexCoordinate, linear: ComplexCoordinate) -> Polynomial {
    vec![constant, linear]
}

fn poly_trim(mut polynomial: Polynomial) -> Polynomial {
    while polynomial.last().is_some_and(|value| value.norm() == 0.0) {
        polynomial.pop();
    }
    polynomial
}

fn poly_add(left: &Polynomial, right: &Polynomial) -> Polynomial {
    let length = left.len().max(right.len());
    let mut sum = Vec::with_capacity(length);
    for index in 0..length {
        let value = left.get(index).copied().unwrap_or_default()
            + right.get(index).copied().unwrap_or_default();
        sum.push(value);
    }
    poly_trim(sum)
}

fn poly_scale(polynomial: &Polynomial, factor: ComplexCoordinate) -> Polynomial {
    poly_trim(polynomial.iter().map(|value| value * factor).collect())
}

fn poly_mul(left: &Polynomial, right: &Polynomial) -> Polynomial {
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

fn poly_eval(polynomial: &Polynomial, value: ComplexCoordinate) -> ComplexCoordinate {
    polynomial
        .iter()
        .rev()
        .fold(ComplexCoordinate::new(0.0, 0.0), |result, coefficient| {
            result * value + coefficient
        })
}

fn conic_pair_poly(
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

fn conic_direction_poly(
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
fn polynomial_roots(coefficients: &Polynomial) -> Vec<ComplexCoordinate> {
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
            .is_some_and(|value| value.norm() <= STANDARD_PRECISION * scale)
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
    // coefficients can all be far below `STANDARD_PRECISION`, and an absolute
    // trim would discard meaningful remainder terms.
    let scale = dividend
        .iter()
        .chain(divisor)
        .map(|value| value.norm())
        .fold(0.0_f64, f64::max);
    let tolerance = STANDARD_PRECISION * scale;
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
            <= STANDARD_PRECISION * scale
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
mod tests {
    use super::{
        conic_conic, conic_conic_with_multiplicity, line_conic, line_conic_with_multiplicity,
    };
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
    fn line_circle_intersections_are_invariant_under_line_scaling() {
        let circle = circle(0.0, 0.0, 1.0);
        for scale in [
            Complex64::new(1.0, 0.0),
            Complex64::new(1e-5, 0.0),
            Complex64::new(-3.0, 4.0),
            Complex64::new(1e5, -2e5),
        ] {
            let line = ProjectiveLine::new(0.0.into(), scale, 0.0.into()).expect("line");
            let points = line_conic_with_multiplicity(line, circle).expect("intersections");
            assert_eq!(points.len(), 2, "scale {scale}: {points:?}");
            assert!(
                points.iter().all(|(point, count)| {
                    *count == 1 && circle.is_incident_with(*point) && line.is_incident_with(*point)
                }),
                "scale {scale}: {points:?}",
            );
            for x in [-1.0, 1.0] {
                assert!(
                    points.iter().any(|(point, _)| {
                        let (actual_x, actual_y) = affine(*point);
                        (actual_x - x).abs() < 1e-8 && actual_y.abs() < 1e-8
                    }),
                    "scale {scale}: {points:?}",
                );
            }
        }
    }

    #[test]
    fn line_circle_keeps_large_complex_roots_and_far_real_roots() {
        let points = line_conic_with_multiplicity(line(0.0, 1.0, -20_000.0), circle(0.0, 0.0, 1.0))
            .expect("complex intersections");
        assert_eq!(points.len(), 2, "{points:?}");
        assert!(
            points.iter().all(|(point, multiplicity)| {
                *multiplicity == 1
                    && point.renderability() == crate::Renderability::NonReal
                    && circle(0.0, 0.0, 1.0).is_incident_with(*point)
                    && line(0.0, 1.0, -20_000.0).is_incident_with(*point)
            }),
            "{points:?}",
        );
        let expected_imaginary = (20_000.0_f64.powi(2) - 1.0).sqrt();
        assert!(
            points.iter().all(|(point, _)| {
                let [x, y, z] = point.coordinates();
                ((y / z).re - 20_000.0).abs() < 1e-8
                    && (x / z).re.abs() < 1e-8
                    && ((x / z).im.abs() - expected_imaginary).abs() < 1e-8
            }),
            "{points:?}",
        );

        let points =
            line_conic_with_multiplicity(line(0.0, 1.0, -1_000_000_000.0), circle(0.0, 0.0, 1.0))
                .expect("large complex intersections");
        assert_eq!(points.len(), 2, "{points:?}");
        assert!(
            points.iter().all(|(point, multiplicity)| {
                let [x, y, z] = point.coordinates();
                *multiplicity == 1
                    && z.norm() > 0.0
                    && ((y / z).re - 1_000_000_000.0).abs() < 1e-6
                    && ((x / z).im.abs() - 1_000_000_000.0).abs() < 1e-6
            }),
            "{points:?}",
        );

        let points =
            line_conic_with_multiplicity(line(0.0, 1.0, 0.0), circle(1_000_000.0, 0.0, 2.0))
                .expect("far real intersections");
        assert_eq!(points.len(), 2, "{points:?}");
        assert!(
            points.iter().all(|(point, multiplicity)| {
                *multiplicity == 1
                    && matches!(point.renderability(), crate::Renderability::Renderable(_))
                    && circle(1_000_000.0, 0.0, 2.0).is_incident_with(*point)
                    && line(0.0, 1.0, 0.0).is_incident_with(*point)
            }),
            "{points:?}",
        );
        assert!(
            points.iter().any(|(point, _)| {
                ((point.coordinates()[0] / point.coordinates()[2]).re - 999_998.0).abs() < 1e-6
            }),
            "{points:?}",
        );
        assert!(
            points.iter().any(|(point, _)| {
                ((point.coordinates()[0] / point.coordinates()[2]).re - 1_000_002.0).abs() < 1e-6
            }),
            "{points:?}",
        );
    }

    #[test]
    fn distant_circle_line_intersections_preserve_local_geometry() {
        let circle = circle(1e9, 0.0, 2.0);
        assert!(!circle.is_incident_with(ProjectivePoint::real_affine(1e9, 0.0)));
        assert!(circle.is_incident_with(ProjectivePoint::real_affine(1e9 + 2.0, 0.0)));
        let scale = crate::ComplexCoordinate::new(3.0, -4.0);
        let scaled_point =
            ProjectivePoint::new(scale * (1e9 + 2.0), 0.0.into(), scale).expect("scaled point");
        assert!(circle.is_incident_with(scaled_point));
        let axis = line(0.0, 1.0, 0.0);
        let roots = line_conic_with_multiplicity(axis, circle).expect("real roots");
        assert_eq!(roots.len(), 2);
        for (point, count) in roots {
            let [x, y, z] = point.coordinates();
            assert_eq!(count, 1);
            assert!((((x / z).re - 1e9).abs() - 2.0).abs() < 1e-6);
            assert!((y / z).norm() < 1e-8);
            assert!(circle.is_incident_with(point));
            assert!(axis.is_incident_with(point));
        }
        let axis = line(0.0, 1.0, -3.0);
        let roots = line_conic_with_multiplicity(axis, circle).expect("complex roots");
        assert_eq!(roots.len(), 2);
        for (point, count) in roots {
            let [x, y, z] = point.coordinates();
            assert_eq!(count, 1);
            assert!(((x / z).re - 1e9).abs() < 1e-6);
            assert!(((x / z).im.abs() - 5.0_f64.sqrt()).abs() < 1e-6);
            assert!(((y / z).re - 3.0).abs() < 1e-8);
            assert!(circle.is_incident_with(point));
            assert!(axis.is_incident_with(point));
        }
        let infinity = line(0.0, 0.0, 1.0);
        let roots = line_conic_with_multiplicity(infinity, circle).expect("circular points");
        assert_eq!(roots.len(), 2);
        assert!(roots.iter().all(|(point, count)| {
            *count == 1 && point.coordinates()[2].norm() == 0.0 && circle.is_incident_with(*point)
        }));
    }

    #[test]
    fn three_point_circle_keeps_local_radius_after_large_translation() {
        let circle = ComplexProjectiveConic::circle_three_points(
            ProjectivePoint::real_affine(1e9 + 2.0, 0.0),
            ProjectivePoint::real_affine(1e9, 2.0),
            ProjectivePoint::real_affine(1e9 - 2.0, 0.0),
        )
        .expect("circle");
        assert!(circle.is_incident_with(ProjectivePoint::real_affine(1e9, -2.0)));
        assert!(!circle.is_incident_with(ProjectivePoint::real_affine(1e9, 0.0)));
        let center = circle.center().expect("center").coordinates();
        assert!(((center[0] / center[2]).re - 1e9).abs() < 1e-6);
        let Some(parameters) = circle.circle else {
            panic!("missing local circle");
        };
        assert!((parameters.radius_squared.re - 4.0).abs() < 1e-6);
    }

    #[test]
    fn distant_complex_circles_keep_finite_and_circular_intersections() {
        let center = |x| {
            ProjectivePoint::new(
                crate::ComplexCoordinate::new(x, 1.0),
                0.0.into(),
                1.0.into(),
            )
            .expect("center")
        };
        let first =
            ComplexProjectiveConic::circle_center_radius(center(1e9), 2.0).expect("first circle");
        let second = ComplexProjectiveConic::circle_center_radius(center(1e9 + 2.0), 2.0)
            .expect("second circle");
        assert_eq!(first.renderability(), crate::ConicRenderability::NonReal);
        assert_eq!(second.renderability(), crate::ConicRenderability::NonReal);
        let roots = conic_conic_with_multiplicity(first, second).expect("intersections");
        assert_eq!(roots.len(), 4, "{roots:?}");
        let mut finite = 0;
        let mut infinite = 0;
        for (point, count) in roots {
            assert_eq!(count, 1);
            assert!(first.is_incident_with(point));
            assert!(second.is_incident_with(point));
            let [x, y, z] = point.coordinates();
            if z.norm() > 0.0 {
                finite += 1;
                assert!(((x / z).re - (1e9 + 1.0)).abs() < 1e-6);
                assert!(((x / z).im - 1.0).abs() < 1e-6);
                assert!(((y / z).re.abs() - 3.0_f64.sqrt()).abs() < 1e-6);
            } else {
                infinite += 1;
            }
        }
        assert_eq!((finite, infinite), (2, 2));
    }

    #[test]
    fn mixed_circle_conic_intersections_allow_complex_coefficient_scaling() {
        let circle = circle(0.0, 0.0, 2.0);
        let coefficients =
            [1.0 / 9.0, 0.0, 1.0, 0.0, 0.0, -1.0].map(crate::ComplexCoordinate::from);
        let scale = crate::ComplexCoordinate::new(3.0, -4.0);
        let ellipse = ComplexProjectiveConic {
            coefficients,
            circle: None,
        };
        let scaled = ComplexProjectiveConic {
            coefficients: coefficients.map(|value| value * scale),
            circle: None,
        };
        for (first, second) in [(circle, scaled), (scaled, circle)] {
            let roots = conic_conic_with_multiplicity(first, second).expect("intersections");
            assert_eq!(roots.len(), 4);
            assert!(roots.iter().all(|(point, count)| {
                *count == 1 && circle.is_incident_with(*point) && ellipse.is_incident_with(*point)
            }));
        }
    }

    #[test]
    fn multiplicities_cover_line_tangency_and_shared_circle_points() {
        let tangent = line_conic_with_multiplicity(line(0.0, 1.0, -1.0), circle(0.0, 0.0, 1.0))
            .expect("tangent");
        assert_eq!(tangent.len(), 1);
        assert_eq!(tangent[0].1, 2);

        let circles = conic_conic_with_multiplicity(circle(0.0, 0.0, 1.0), circle(2.0, 0.0, 1.0))
            .expect("tangent circles");
        assert_eq!(
            circles
                .iter()
                .map(|(_, multiplicity)| multiplicity)
                .sum::<usize>(),
            4,
        );
        assert!(
            circles.iter().any(|(point, multiplicity)| {
                *multiplicity == 2 && point.is_equivalent_to(ProjectivePoint::real_affine(1.0, 0.0))
            }),
            "{circles:?}",
        );
    }

    #[test]
    fn near_tangent_line_keeps_separated_real_and_complex_roots() {
        for offset in [-1e-4, 1e-4] {
            let points = line_conic_with_multiplicity(
                line(0.0, 1.0, -(1.0 + offset)),
                circle(0.0, 0.0, 1.0),
            )
            .expect("near tangent");
            assert_eq!(points.len(), 2, "{offset}: {points:?}");
            assert!(points.iter().all(|(_, multiplicity)| *multiplicity == 1));
            for (point, _) in points {
                assert!(circle(0.0, 0.0, 1.0).is_incident_with(point));
                assert!(line(0.0, 1.0, -(1.0 + offset)).is_incident_with(point));
            }
        }
    }

    #[test]
    fn multiplicities_detect_fourth_order_contact() {
        let first = ComplexProjectiveConic {
            circle: None,
            coefficients: [
                0.0.into(),
                0.0.into(),
                1.0.into(),
                (-1.0).into(),
                0.0.into(),
                0.0.into(),
            ],
        };
        let second = ComplexProjectiveConic {
            circle: None,
            coefficients: [
                1.0.into(),
                0.0.into(),
                1.0.into(),
                (-1.0).into(),
                0.0.into(),
                0.0.into(),
            ],
        };
        let intersections = conic_conic_with_multiplicity(first, second).expect("contact");
        assert_eq!(intersections.len(), 1, "{intersections:?}");
        assert_eq!(intersections[0].1, 4, "{intersections:?}");
        assert!(
            intersections[0]
                .0
                .is_equivalent_to(ProjectivePoint::real_affine(0.0, 0.0)),
        );
    }

    #[test]
    fn multiplicities_include_degenerate_components_and_infinite_double_roots() {
        let double_line = ComplexProjectiveConic {
            circle: None,
            coefficients: [
                1.0.into(),
                0.0.into(),
                0.0.into(),
                0.0.into(),
                0.0.into(),
                0.0.into(),
            ],
        };
        let points = conic_conic_with_multiplicity(double_line, circle(0.0, 0.0, 1.0))
            .expect("double line and circle");
        assert_eq!(points.len(), 2, "{points:?}");
        assert!(
            points.iter().all(|(_, multiplicity)| *multiplicity == 2),
            "{points:?}",
        );

        let parallel_lines = ComplexProjectiveConic {
            circle: None,
            coefficients: [
                1.0.into(),
                0.0.into(),
                0.0.into(),
                0.0.into(),
                0.0.into(),
                (-1.0).into(),
            ],
        };
        let points = line_conic_with_multiplicity(line(1.0, 0.0, 0.0), parallel_lines)
            .expect("parallel components");
        assert_eq!(points.len(), 1);
        assert_eq!(points[0].1, 2);
        assert!(points[0].0.is_equivalent_to(
            ProjectivePoint::new(0.0.into(), 1.0.into(), 0.0.into()).expect("point")
        ));
    }

    #[test]
    fn conic_intersections_order_finite_real_before_real_infinity() {
        let first = ComplexProjectiveConic {
            circle: None,
            coefficients: [
                0.0.into(),
                0.0.into(),
                1.0.into(),
                0.5.into(),
                0.0.into(),
                (-1.0).into(),
            ],
        };
        let second = ComplexProjectiveConic {
            circle: None,
            coefficients: [
                0.0.into(),
                1.0.into(),
                1.0.into(),
                0.5.into(),
                0.0.into(),
                (-1.0).into(),
            ],
        };
        let mut points = conic_conic_with_multiplicity(first, second).expect("intersections");
        points.sort_by(|(left, _), (right, _)| {
            crate::projective::compare_points_by_category(left, right)
        });
        assert_eq!(points.len(), 4, "{points:?}");
        let remaining: Vec<_> = points
            .into_iter()
            .map(|(point, _)| point)
            .filter(|point| !point.is_equivalent_to(ProjectivePoint::real_affine(0.0, 1.0)))
            .collect();
        assert!(
            remaining[1].is_equivalent_to(ProjectivePoint::real_affine(2.0, 0.0)),
            "{remaining:?}",
        );
        assert!(
            remaining[2].is_equivalent_to(
                ProjectivePoint::new(1.0.into(), 0.0.into(), 0.0.into()).expect("infinity")
            ),
            "{remaining:?}",
        );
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
    fn two_circles_meet_in_four_points_including_the_circular_ones() {
        let points = conic_conic(circle(0.0, 0.0, 1.0), circle(1.0, 0.0, 1.0)).expect("circles");
        assert_eq!(points.len(), 4);
        let mut ys: Vec<_> = points
            .iter()
            .filter_map(|point| match point.renderability() {
                crate::Renderability::Renderable(point) => {
                    assert!((point.x - 0.5).abs() < 1e-9);
                    Some(point.y)
                }
                _ => None,
            })
            .collect();
        assert_eq!(ys.len(), 2);
        ys.sort_by(f64::total_cmp);
        assert!((ys[0] + 3.0_f64.sqrt() / 2.0).abs() < 1e-9);
        assert!((ys[1] - 3.0_f64.sqrt() / 2.0).abs() < 1e-9);
    }

    #[test]
    fn tangent_circles_yield_the_tangent_and_circular_points() {
        let points = conic_conic(circle(0.0, 0.0, 1.0), circle(2.0, 0.0, 1.0)).expect("circles");
        assert_eq!(points.len(), 3);
        assert!(
            points[2].is_equivalent_to(
                ProjectivePoint::new(1.0.into(), Complex64::new(0.0, -1.0), 0.0.into())
                    .expect("circular point")
            ),
            "{points:?}",
        );
        let renderable: Vec<_> = points
            .iter()
            .filter_map(|point| match point.renderability() {
                crate::Renderability::Renderable(point) => Some(point),
                _ => None,
            })
            .collect();
        assert_eq!(renderable.len(), 1);
        assert!((renderable[0].x - 1.0).abs() < 1e-9 && renderable[0].y.abs() < 1e-9);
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
            Err(crate::ProjectiveError::NonUniqueIntersection),
        );
    }

    #[test]
    fn two_ellipses_return_four_intersections() {
        // Reconstructed from the tablet project: ellipse_2 has foci point_1 and
        // point_2 through point_4, ellipse_3 has foci point_2 and point_3
        // through point_5.
        use crate::ProjectivePoint;
        let point_1 = ProjectivePoint::real_affine(-6.093_999_862_670_898, 1.026_999_592_781_067);
        let point_2 =
            ProjectivePoint::real_affine(-7.716_000_080_108_643, -1.787_000_417_709_350_6);
        let point_3 =
            ProjectivePoint::real_affine(-2.704_939_842_224_121, -3.621_975_183_486_938_5);
        let point_4 = ProjectivePoint::real_affine(-4.489_000_320_434_57, 1.711_999_535_560_608);
        let point_5 = ProjectivePoint::real_affine(-4.703_333_377_838_135, -5.649_884_223_937_988);
        let ellipse_2 = ComplexProjectiveConic::ellipse_foci_point(point_1, point_2, point_4)
            .expect("ellipse_2");
        let ellipse_3 = ComplexProjectiveConic::ellipse_foci_point(point_2, point_3, point_5)
            .expect("ellipse_3");

        let points = conic_conic(ellipse_2, ellipse_3).expect("intersections");
        assert_eq!(points.len(), 4, "{points:?}");
        let with_multiplicity = conic_conic_with_multiplicity(ellipse_2, ellipse_3)
            .expect("intersections with multiplicity");
        assert_eq!(with_multiplicity.len(), 4, "{with_multiplicity:?}");
        assert!(
            with_multiplicity
                .iter()
                .all(|(_, multiplicity)| *multiplicity == 1),
        );
        for point in &points {
            assert!(ellipse_2.is_incident_with(*point), "{point:?}");
            assert!(ellipse_3.is_incident_with(*point), "{point:?}");
        }
        let real: Vec<_> = points
            .iter()
            .map(|point| super::is_real_point(*point))
            .collect();
        assert_eq!(real, vec![true, true, false, false], "{points:?}");
    }

    #[test]
    fn invalid_points_sort_after_finite_complex_points() {
        use crate::ProjectivePoint;
        let real = ProjectivePoint::real_affine(1.0, 2.0);
        let finite_complex = ProjectivePoint::new(
            Complex64::new(1.0, 2.0),
            Complex64::new(3.0, 4.0),
            Complex64::new(1.0, 0.0),
        )
        .expect("finite complex point");
        let non_finite = ProjectivePoint::from_raw_coordinates([
            Complex64::new(f64::NAN, 0.0),
            Complex64::new(f64::INFINITY, 0.0),
            Complex64::new(1.0, 0.0),
        ]);
        let zero = ProjectivePoint::from_raw_coordinates([
            Complex64::new(0.0, 0.0),
            Complex64::new(0.0, 0.0),
            Complex64::new(0.0, 0.0),
        ]);

        let mut points = [non_finite, finite_complex, zero, real];
        points.sort_by(super::compare_points);
        assert_eq!(points[0], real);
        assert_eq!(points[1], finite_complex);
        assert!(points[2].normalized_coordinates().is_none());
        assert!(points[3].normalized_coordinates().is_none());
    }

    #[test]
    fn real_intersections_are_ordered_before_imaginary_ones() {
        let circle = circle(0.0, 0.0, 1.0);
        let parabola = ComplexProjectiveConic {
            circle: None,
            coefficients: [
                1.0.into(),
                0.0.into(),
                0.0.into(),
                0.0.into(),
                (-1.0).into(),
                0.0.into(),
            ],
        };
        let points = conic_conic(circle, parabola).expect("intersections");
        assert_eq!(points.len(), 4);
        let real: Vec<_> = points
            .iter()
            .map(|point| super::is_real_point(*point))
            .collect();
        assert_eq!(real, vec![true, true, false, false]);
        for point in &points {
            assert!(circle.is_incident_with(*point));
            assert!(parabola.is_incident_with(*point));
        }

        let scaled = ComplexProjectiveConic {
            circle: None,
            coefficients: parabola
                .coefficients
                .map(|value| value * Complex64::new(0.0, 2.0)),
        };
        let scaled_points = conic_conic(circle, scaled).expect("scaled intersections");
        let scaled_real: Vec<_> = scaled_points
            .iter()
            .map(|point| super::is_real_point(*point))
            .collect();
        assert_eq!(scaled_real, vec![true, true, false, false]);
    }
}
