use super::super::{ComplexProjectiveConic, TangentCandidate, canonical_intersection_pair};
use super::EvaluationContext;
use super::errors::projective_error;
use crate::{EvaluationError, ProjectiveError};

pub(super) fn stable_common_tangent_candidates(
    label: &crate::Label,
    first_label: &crate::Label,
    second_label: &crate::Label,
    first: &ComplexProjectiveConic,
    second: &ComplexProjectiveConic,
    context: &mut EvaluationContext,
) -> Result<Vec<Option<crate::ProjectiveLine>>, EvaluationError> {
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
    let orientation_conic = if first_label <= second_label {
        first
    } else {
        second
    };
    let slots = collect_tangent_slots(label, &candidates, orientation_conic)?;
    if slots.lines.len() > 4 {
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
        .assign_projective_lines(&slots.lines, 4))
}

struct TangentSlots {
    lines: Vec<crate::ProjectiveLine>,
}

fn collect_tangent_slots(
    label: &crate::Label,
    candidates: &[TangentCandidate],
    conic: &ComplexProjectiveConic,
) -> Result<TangentSlots, EvaluationError> {
    let mut slots = TangentSlots { lines: Vec::new() };
    for candidate in candidates {
        if candidate.multiplicity == 0 {
            return Err(projective_error(
                label,
                ProjectiveError::UnreliableConicIntersection,
            ));
        }
        for _ in 0..candidate.multiplicity {
            slots
                .lines
                .push(super::orient_tangent(conic, candidate.line));
        }
    }
    Ok(slots)
}
