//! Deterministic product ordering for tangent candidates.

use std::cmp::Ordering;
use std::f64::consts::TAU;

use super::super::intersection::conic_conic_with_multiplicity;
use super::super::object::ComplexProjectiveConic;
use crate::{
    AffineConic, ConicRenderability, ProjectiveError, ProjectiveLine, ProjectivePoint,
    RealAffineLine, RealAffinePoint, Renderability, STANDARD_PRECISION,
};

/// Whether a common tangent touches the two circles on the same or opposite
/// sides of the line.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum TangentSide {
    /// The two finite real circle centers are on the same side.
    Outer,
    /// The two finite real circle centers are on opposite sides.
    Inner,
    /// The input is not two finite real non-degenerate circles.
    Unclassified,
}

/// Whether the line can be represented in the current real affine chart.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum TangentRenderability {
    /// The candidate is a finite real affine line.
    Renderable,
    /// Includes `AtInfinity`, `NonReal`, and `NumericallyUncertain`.
    NotRenderable,
}

/// Metadata attached to one tangent candidate.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct TangentCandidate {
    /// The projective tangent line.
    pub line: ProjectiveLine,
    /// Algebraic intersection multiplicity in the dual conic solve.
    pub multiplicity: usize,
    /// Same-side/opposite-side classification when it is defined.
    pub side: TangentSide,
    /// Affine chart renderability.
    pub renderability: TangentRenderability,
}

impl TangentCandidate {
    #[must_use]
    pub(crate) fn group(self) -> TangentGroup {
        TangentGroup {
            side: self.side,
            renderability: self.renderability,
        }
    }
}

/// Stable branch grouping for common tangent slots.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct TangentGroup {
    /// Affine chart renderability.
    pub renderability: TangentRenderability,
    /// Same-side/opposite-side classification.
    pub side: TangentSide,
}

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
        Ok(self
            .tangent_candidates_from_point(point)?
            .into_iter()
            .map(|candidate| (candidate.line, candidate.multiplicity))
            .collect())
    }

    /// Returns point-tangent candidates with explicit chart metadata.
    ///
    /// Point tangents do not have an outer/inner common-tangent classification,
    /// so their side is always [`TangentSide::Unclassified`].
    ///
    /// # Errors
    ///
    /// Returns the same errors as [`Self::tangent_lines_from_point`].
    pub fn tangent_candidates_from_point(
        &self,
        point: ProjectivePoint,
    ) -> Result<Vec<TangentCandidate>, ProjectiveError> {
        let candidates = self.tangent_lines_from_point(point)?;
        let mut candidates: Vec<_> = candidates
            .into_iter()
            .map(|(line, multiplicity)| TangentCandidate {
                line,
                multiplicity,
                side: TangentSide::Unclassified,
                renderability: line_renderability(line),
            })
            .collect();
        candidates.sort_by(|left, right| compare_candidates(self, None, left, right));
        Ok(candidates)
    }

    /// Returns common tangent candidates of two primal conics in canonical order.
    ///
    /// The arguments are the two conics whose tangent lines are requested; the
    /// returned lines are their common tangents, not the dual intersection
    /// points. Candidates are grouped by current affine-chart renderability,
    /// then by outer/inner classification. For two non-degenerate finite real
    /// circles only, center-side signs classify outer before inner tangents. In
    /// that restricted case, a renderable inner tangent implies a renderable
    /// outer tangent because `d >= r1 + r2` implies `d >= |r1 - r2|`; this
    /// implication is not generalized to arbitrary conics, complex circles, or
    /// uncertain candidates. Contact geometry is unordered between the two
    /// conics, with normalized dual-point order as the deterministic tie-breaker.
    ///
    /// A parabola has a center at infinity, so this method intentionally marks
    /// its side classification as unclassified. This method is also stateless:
    /// persistent branch identity belongs to a later construction-state adapter,
    /// not to canonical ordering.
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
        Ok(self
            .common_tangent_candidates(other)?
            .into_iter()
            .map(|candidate| (candidate.line, candidate.multiplicity))
            .collect())
    }

    /// Returns common tangent candidates with explicit classification metadata.
    ///
    /// # Errors
    ///
    /// Returns [`ProjectiveError::DegenerateConic`] when either primal conic
    /// cannot be dualized, or an intersection error when the dual conics do not
    /// define a finite candidate set.
    pub fn common_tangent_candidates(
        &self,
        other: &Self,
    ) -> Result<Vec<TangentCandidate>, ProjectiveError> {
        let first_dual = dual_conic(self)?;
        let second_dual = dual_conic(other)?;
        let candidates = conic_conic_with_multiplicity(first_dual, second_dual)?
            .into_iter()
            .map(|(line_as_point, multiplicity)| {
                let [a, b, c] = line_as_point.coordinates();
                ProjectiveLine::new(a, b, c).map(|line| TangentCandidate {
                    line,
                    multiplicity,
                    side: TangentSide::Unclassified,
                    renderability: line_renderability(line),
                })
            })
            .collect::<Result<Vec<_>, _>>()?;
        let circles = finite_real_circle_pair(self, other);
        let mut candidates = candidates;
        for candidate in &mut candidates {
            candidate.side = circles
                .and_then(|(first, second)| side_class(candidate.line, first, second))
                .unwrap_or(TangentSide::Unclassified);
        }
        candidates.sort_by(|left, right| compare_candidates(self, Some(other), left, right));
        Ok(candidates)
    }
}

fn dual_conic(conic: &ComplexProjectiveConic) -> Result<ComplexProjectiveConic, ProjectiveError> {
    Ok(ComplexProjectiveConic {
        coefficients: conic.dual_conic_coefficients()?,
        circle: None,
    })
}

fn compare_contact_geometry(
    first: &ComplexProjectiveConic,
    second: Option<&ComplexProjectiveConic>,
    left: ProjectiveLine,
    right: ProjectiveLine,
) -> Ordering {
    let Some(second) = second else {
        return Ordering::Equal;
    };
    unordered_contact_points(first, second, left)
        .cmp(&unordered_contact_points(first, second, right))
}

fn compare_candidates(
    first: &ComplexProjectiveConic,
    second: Option<&ComplexProjectiveConic>,
    left: &TangentCandidate,
    right: &TangentCandidate,
) -> Ordering {
    left.group()
        .cmp(&right.group())
        .then_with(|| compare_contact_geometry(first, second, left.line, right.line))
        .then_with(|| compare_dual_points(left.line, right.line))
}

fn line_renderability(line: ProjectiveLine) -> TangentRenderability {
    match line.renderability() {
        Renderability::Renderable(_) => TangentRenderability::Renderable,
        Renderability::AtInfinity
        | Renderability::NonReal
        | Renderability::NumericallyUncertain => TangentRenderability::NotRenderable,
    }
}

fn finite_real_circle_pair(
    first: &ComplexProjectiveConic,
    second: &ComplexProjectiveConic,
) -> Option<(RealAffinePoint, RealAffinePoint)> {
    let first = match first.renderability() {
        ConicRenderability::Renderable(AffineConic::Circle(circle)) => Some(circle.center),
        _ => None,
    };
    let second = match second.renderability() {
        ConicRenderability::Renderable(AffineConic::Circle(circle)) => Some(circle.center),
        _ => None,
    };
    first.zip(second)
}

fn side_class(
    line: ProjectiveLine,
    first_center: RealAffinePoint,
    second_center: RealAffinePoint,
) -> Option<TangentSide> {
    let Renderability::Renderable(RealAffineLine { a, b, c }) = line.renderability() else {
        return None;
    };
    let first_side = a * first_center.x + b * first_center.y + c;
    let second_side = a * second_center.x + b * second_center.y + c;
    if !first_side.is_finite()
        || !second_side.is_finite()
        || first_side.abs() <= STANDARD_PRECISION
        || second_side.abs() <= STANDARD_PRECISION
    {
        return None;
    }
    if first_side.is_sign_positive() == second_side.is_sign_positive() {
        Some(TangentSide::Outer)
    } else {
        Some(TangentSide::Inner)
    }
}

fn unordered_contact_points(
    first: &ComplexProjectiveConic,
    second: &ComplexProjectiveConic,
    line: ProjectiveLine,
) -> ContactGeometryKey {
    let Some(first_contact) = first.tangent_point(line).ok() else {
        return ContactGeometryKey::Unavailable;
    };
    let Some(second_contact) = second.tangent_point(line).ok() else {
        return ContactGeometryKey::Unavailable;
    };
    if let (Some(first_angle), Some(second_angle)) = (
        contact_angle(first, first_contact),
        contact_angle(second, second_contact),
    ) {
        return if first_angle <= second_angle {
            ContactGeometryKey::Angles(first_angle, second_angle)
        } else {
            ContactGeometryKey::Angles(second_angle, first_angle)
        };
    }
    if crate::projective::compare_points(&first_contact, &second_contact).is_gt() {
        ContactGeometryKey::Pair(second_contact, first_contact)
    } else {
        ContactGeometryKey::Pair(first_contact, second_contact)
    }
}

fn contact_angle(conic: &ComplexProjectiveConic, contact: ProjectivePoint) -> Option<f64> {
    let center = finite_real_center(conic)?;
    let Renderability::Renderable(contact) = contact.renderability() else {
        return None;
    };
    let dx = contact.x - center.x;
    let dy = contact.y - center.y;
    let length = dx.hypot(dy);
    (length.is_finite() && length > STANDARD_PRECISION).then(|| dy.atan2(dx).rem_euclid(TAU))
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

#[derive(Clone, Copy, PartialEq)]
enum ContactGeometryKey {
    Angles(f64, f64),
    Pair(ProjectivePoint, ProjectivePoint),
    Unavailable,
}

impl Eq for ContactGeometryKey {}

impl Ord for ContactGeometryKey {
    fn cmp(&self, other: &Self) -> Ordering {
        match (self, other) {
            (Self::Angles(left_first, left_second), Self::Angles(right_first, right_second)) => {
                left_first
                    .total_cmp(right_first)
                    .then_with(|| left_second.total_cmp(right_second))
            }
            (Self::Pair(left_first, left_second), Self::Pair(right_first, right_second)) => {
                crate::projective::compare_points(left_first, right_first)
                    .then_with(|| crate::projective::compare_points(left_second, right_second))
            }
            (Self::Angles(_, _), Self::Pair(_, _) | Self::Unavailable)
            | (Self::Pair(_, _), Self::Unavailable) => Ordering::Less,
            (Self::Pair(_, _) | Self::Unavailable, Self::Angles(_, _))
            | (Self::Unavailable, Self::Pair(_, _)) => Ordering::Greater,
            (Self::Unavailable, Self::Unavailable) => Ordering::Equal,
        }
    }
}

impl PartialOrd for ContactGeometryKey {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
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
