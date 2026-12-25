use super::super::{
    ComplexProjectiveConic, TangentCandidate, TangentGroup, canonical_intersection_pair,
};
use super::{EvaluationContext, projective_error};
use crate::{EvaluationError, ProjectiveError, ProjectivePoint};

pub(super) fn stable_common_tangent_candidates(
    label: &crate::Label,
    first_label: &crate::Label,
    second_label: &crate::Label,
    first: &ComplexProjectiveConic,
    second: &ComplexProjectiveConic,
    context: &mut EvaluationContext,
) -> Result<Vec<(crate::ProjectiveLine, usize)>, EvaluationError> {
    let candidates = first
        .common_tangent_candidates(second)
        .map_err(|source| projective_error(label, source))?;
    let slots = collect_tangent_slots(label, &candidates)?;
    if slots.points.len() > 4 {
        return Err(projective_error(
            label,
            ProjectiveError::UnsupportedConicIntersection,
        ));
    }
    Ok(assign_tangent_slots(
        first_label,
        second_label,
        &slots,
        context,
    ))
}

struct TangentSlots {
    points: Vec<ProjectivePoint>,
    groups: Vec<TangentGroup>,
    lines: Vec<crate::ProjectiveLine>,
}

fn collect_tangent_slots(
    label: &crate::Label,
    candidates: &[TangentCandidate],
) -> Result<TangentSlots, EvaluationError> {
    let mut slots = TangentSlots {
        points: Vec::new(),
        groups: Vec::new(),
        lines: Vec::new(),
    };
    for candidate in candidates {
        let [a, b, c] = candidate.line.coefficients();
        let point =
            ProjectivePoint::new(a, b, c).map_err(|source| projective_error(label, source))?;
        if candidate.multiplicity == 0 {
            return Err(projective_error(
                label,
                ProjectiveError::UnreliableConicIntersection,
            ));
        }
        for _ in 0..candidate.multiplicity {
            slots.points.push(point);
            slots.groups.push(candidate.group());
            slots.lines.push(candidate.line);
        }
    }
    Ok(slots)
}

fn assign_tangent_slots(
    first_label: &crate::Label,
    second_label: &crate::Label,
    slots: &TangentSlots,
    context: &mut EvaluationContext,
) -> Vec<(crate::ProjectiveLine, usize)> {
    let (key, _) = canonical_intersection_pair(first_label, second_label);
    let assigned = context
        .branches
        .common_tangents
        .entry(key)
        .or_default()
        .assign_grouped(&slots.points, &slots.groups, 4);
    let mut used = vec![false; slots.lines.len()];
    assigned
        .into_iter()
        .filter_map(|slot| {
            let point = slot?;
            let index = slots.lines.iter().enumerate().position(|(index, line)| {
                !used[index]
                    && ProjectivePoint::new(
                        line.coefficients()[0],
                        line.coefficients()[1],
                        line.coefficients()[2],
                    )
                    .is_ok_and(|candidate| candidate.is_equivalent_to(point))
            })?;
            used[index] = true;
            Some((slots.lines[index], 1))
        })
        .collect()
}
