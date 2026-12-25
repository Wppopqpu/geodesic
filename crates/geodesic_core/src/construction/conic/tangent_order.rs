//! Deterministic product ordering for tangent candidates.

use std::cmp::Ordering;
use std::f64::consts::{PI, TAU};

use super::super::intersection::conic_conic_with_multiplicity;
use super::super::object::ComplexProjectiveConic;
use crate::{
    ProjectiveError, ProjectiveLine, ProjectivePoint, RealAffineLine, RealAffinePoint,
    Renderability, STANDARD_PRECISION,
};

type TangentCandidate = (ProjectiveLine, usize);

impl ComplexProjectiveConic {
    /// Returns tangent candidates from `point` in canonical product order.
    ///
    /// This is the ordered counterpart of [`Self::tangent_lines_from_point`].
    /// Real affine lines are placed before complex or otherwise uncertain
    /// lines. When the conic has a finite real center, real candidates are
    /// ordered by the angle of their contact point around that center; the
    /// normalized dual-point order is the deterministic tie-breaker.
    ///
    /// The order is stateless. It is deterministic for one evaluated set of
    /// candidates, but it does not preserve a branch identity across frames.
    ///
    /// # Errors
    ///
    /// Returns the same errors as [`Self::tangent_lines_from_point`].
    pub fn canonical_tangent_lines_from_point(
        &self,
        point: ProjectivePoint,
    ) -> Result<Vec<(ProjectiveLine, usize)>, ProjectiveError> {
        let candidates = self.tangent_lines_from_point(point)?;
        Ok(order_candidates(self, candidates, None))
    }

    /// Returns common tangent candidates of two primal conics in canonical order.
    ///
    /// The arguments are the two conics whose tangent lines are requested; the
    /// returned lines are their common tangents, not the dual intersection
    /// points. Real affine lines precede complex or uncertain lines. If both
    /// conics have finite real centers, real lines are grouped with same-side
    /// tangents first (the outer group for two circles), then opposite-side
    /// tangents (the inner group), and each group is ordered by contact angle
    /// around the first conic's center. The normalized dual-point order is used
    /// whenever an angle or side classification is unavailable.
    ///
    /// A parabola has a center at infinity, so this method intentionally falls
    /// back to the canonical order of its tangent lines represented as dual
    /// points. This method is also stateless: persistent branch identity belongs
    /// to a later construction-state adapter, not to canonical ordering.
    ///
    /// # Errors
    ///
    /// Returns [`ProjectiveError::DegenerateConic`] when either primal conic
    /// cannot be dualized, or an intersection error when the dual conics do not
    /// define a finite candidate set.
    pub fn canonical_common_tangent_lines(
        &self,
        other: &Self,
    ) -> Result<Vec<(ProjectiveLine, usize)>, ProjectiveError> {
        let first_dual = dual_conic(self)?;
        let second_dual = dual_conic(other)?;
        let candidates = conic_conic_with_multiplicity(first_dual, second_dual)?
            .into_iter()
            .map(|(line_as_point, multiplicity)| {
                let [a, b, c] = line_as_point.coordinates();
                ProjectiveLine::new(a, b, c).map(|line| (line, multiplicity))
            })
            .collect::<Result<Vec<_>, _>>()?;
        Ok(order_candidates(self, candidates, Some(other)))
    }
}

fn dual_conic(conic: &ComplexProjectiveConic) -> Result<ComplexProjectiveConic, ProjectiveError> {
    Ok(ComplexProjectiveConic {
        coefficients: conic.dual_conic_coefficients()?,
        circle: None,
    })
}

fn order_candidates(
    first: &ComplexProjectiveConic,
    mut candidates: Vec<TangentCandidate>,
    second: Option<&ComplexProjectiveConic>,
) -> Vec<TangentCandidate> {
    candidates.sort_by(|left, right| compare_candidates(first, second, left, right));
    candidates
}

fn compare_candidates(
    first: &ComplexProjectiveConic,
    second: Option<&ComplexProjectiveConic>,
    left: &TangentCandidate,
    right: &TangentCandidate,
) -> Ordering {
    let left_real = real_line_rank(left.0);
    let right_real = real_line_rank(right.0);
    left_real
        .cmp(&right_real)
        .then_with(|| {
            if left_real != 0 {
                return Ordering::Equal;
            }
            compare_real_candidates(first, second, left.0, right.0)
        })
        .then_with(|| compare_dual_points(left.0, right.0))
}

fn compare_real_candidates(
    first: &ComplexProjectiveConic,
    second: Option<&ComplexProjectiveConic>,
    left: ProjectiveLine,
    right: ProjectiveLine,
) -> Ordering {
    if let Some(second) = second
        && (finite_real_center(first).is_none() || finite_real_center(second).is_none())
    {
        return Ordering::Equal;
    }
    if second.is_none() && finite_real_center(first).is_none() {
        return Ordering::Equal;
    }
    let side_order = second
        .and_then(|second| compare_sides(first, second, left, right))
        .unwrap_or(Ordering::Equal);
    side_order
        .then_with(|| compare_angle(first, left, right))
        .then_with(|| compare_dual_points(left, right))
}

fn real_line_rank(line: ProjectiveLine) -> u8 {
    match line.renderability() {
        Renderability::Renderable(_) | Renderability::AtInfinity => 0,
        Renderability::NonReal | Renderability::NumericallyUncertain => 1,
    }
}

fn compare_sides(
    first: &ComplexProjectiveConic,
    second: &ComplexProjectiveConic,
    left: ProjectiveLine,
    right: ProjectiveLine,
) -> Option<Ordering> {
    let first_center = finite_real_center(first)?;
    let second_center = finite_real_center(second)?;
    let left_side = side_class(left, first_center, second_center);
    let right_side = side_class(right, first_center, second_center);
    Some(left_side.cmp(&right_side))
}

#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum SideClass {
    Same,
    Uncertain,
    Opposite,
}

fn side_class(
    line: ProjectiveLine,
    first_center: RealAffinePoint,
    second_center: RealAffinePoint,
) -> SideClass {
    let Renderability::Renderable(RealAffineLine { a, b, c }) = line.renderability() else {
        return SideClass::Uncertain;
    };
    let first_side = a * first_center.x + b * first_center.y + c;
    let second_side = a * second_center.x + b * second_center.y + c;
    if !first_side.is_finite()
        || !second_side.is_finite()
        || first_side.abs() <= STANDARD_PRECISION
        || second_side.abs() <= STANDARD_PRECISION
    {
        return SideClass::Uncertain;
    }
    if first_side.is_sign_positive() == second_side.is_sign_positive() {
        SideClass::Same
    } else {
        SideClass::Opposite
    }
}

fn compare_angle(
    conic: &ComplexProjectiveConic,
    left: ProjectiveLine,
    right: ProjectiveLine,
) -> Ordering {
    angle_key(conic, left)
        .cmp(&angle_key(conic, right))
        .then_with(|| line_angle_key(left).cmp(&line_angle_key(right)))
}

fn angle_key(conic: &ComplexProjectiveConic, line: ProjectiveLine) -> AngleKey {
    let Some(center) = finite_real_center(conic) else {
        return AngleKey::Unavailable;
    };
    let Ok(contact) = conic.tangent_point(line) else {
        return AngleKey::Unavailable;
    };
    let Renderability::Renderable(contact) = contact.renderability() else {
        return AngleKey::Unavailable;
    };
    let dx = contact.x - center.x;
    let dy = contact.y - center.y;
    let length = dx.hypot(dy);
    if !length.is_finite() || length <= STANDARD_PRECISION {
        AngleKey::Unavailable
    } else {
        AngleKey::Value(dy.atan2(dx).rem_euclid(TAU))
    }
}

#[derive(Clone, Copy, PartialEq)]
enum AngleKey {
    Value(f64),
    Unavailable,
}

impl Eq for AngleKey {}

impl PartialOrd for AngleKey {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

impl Ord for AngleKey {
    fn cmp(&self, other: &Self) -> Ordering {
        match (self, other) {
            (Self::Value(left), Self::Value(right)) => left.total_cmp(right),
            (Self::Value(_), Self::Unavailable) => Ordering::Less,
            (Self::Unavailable, Self::Value(_)) => Ordering::Greater,
            (Self::Unavailable, Self::Unavailable) => Ordering::Equal,
        }
    }
}

fn line_angle_key(line: ProjectiveLine) -> AngleKey {
    let Renderability::Renderable(RealAffineLine { a, b, .. }) = line.renderability() else {
        return AngleKey::Unavailable;
    };
    let angle = b.atan2(a).rem_euclid(PI);
    if angle.is_finite() {
        AngleKey::Value(angle)
    } else {
        AngleKey::Unavailable
    }
}

fn finite_real_center(conic: &ComplexProjectiveConic) -> Option<RealAffinePoint> {
    let center = conic.center().ok()?;
    match center.renderability() {
        Renderability::Renderable(center) => Some(center),
        Renderability::AtInfinity
        | Renderability::NonReal
        | Renderability::NumericallyUncertain => None,
    }
}

fn compare_dual_points(left: ProjectiveLine, right: ProjectiveLine) -> Ordering {
    let [left_a, left_b, left_c] = left.coefficients();
    let [right_a, right_b, right_c] = right.coefficients();
    match (
        ProjectivePoint::new(left_a, left_b, left_c),
        ProjectivePoint::new(right_a, right_b, right_c),
    ) {
        (Ok(left), Ok(right)) => crate::projective::compare_points(&left, &right),
        (Ok(_), Err(_)) => Ordering::Less,
        (Err(_), Ok(_)) => Ordering::Greater,
        (Err(_), Err(_)) => Ordering::Equal,
    }
}
