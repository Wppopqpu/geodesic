use super::super::{
    ComplexProjectiveConic, TangentCandidate, TangentGroup, canonical_intersection_pair,
};
use super::EvaluationContext;
use super::errors::projective_error;
use crate::{EvaluationError, ProjectiveError, ProjectivePoint};

pub(super) fn stable_common_tangent_candidates(
    label: &crate::Label,
    first_label: &crate::Label,
    second_label: &crate::Label,
    first: &ComplexProjectiveConic,
    second: &ComplexProjectiveConic,
    context: &mut EvaluationContext,
) -> Result<Vec<(crate::ProjectiveLine, usize)>, EvaluationError> {
    let (key, _) = canonical_intersection_pair(first_label, second_label);
    let candidates = if let Some(candidates) = context.cache.common_tangent_candidates.get(&key) {
        candidates
            .clone()
            .map_err(|source| projective_error(label, source))?
    } else {
        let candidates = first.common_tangent_candidates(second);
        context
            .cache
            .common_tangent_candidates
            .insert(key.clone(), candidates.clone());
        candidates.map_err(|source| projective_error(label, source))?
    };
    let slots = collect_tangent_slots(label, &candidates)?;
    if slots.points.len() > 4 {
        return Err(projective_error(
            label,
            ProjectiveError::UnsupportedConicIntersection,
        ));
    }
    Ok(context
        .branches
        .common_tangents
        .entry(key)
        .or_default()
        .assign_projective_lines(&slots.points, &slots.lines, Some(&slots.groups), 4))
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
