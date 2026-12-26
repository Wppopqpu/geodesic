use super::super::ComplexProjectiveConic;
use super::EvaluationContext;
use crate::{EvaluationError, Label, ProjectiveLine, ProjectivePoint};

/// Evaluates point/conic tangent slots through the generic projective
/// point/line continuity matcher. Candidate ordering is supplied by the
/// point-tangent canonical sorter; the matcher never knows tangent groups,
/// sides, or contact-angle ordering.
pub(super) fn stable_point_tangent_candidates(
    label: &Label,
    point_label: &Label,
    conic_label: &Label,
    point: ProjectivePoint,
    conic: &ComplexProjectiveConic,
    context: &mut EvaluationContext,
) -> Result<Vec<(ProjectiveLine, usize)>, EvaluationError> {
    let key = (point_label.clone(), conic_label.clone());
    let candidates = if let Some(candidates) = context.cache.point_tangent_candidates.get(&key) {
        candidates
            .clone()
            .map_err(|source| super::errors::projective_error(label, source))?
    } else {
        let candidates = conic.canonical_tangent_lines_from_point(point);
        let cached = candidates.clone();
        context.cache.point_tangent_candidates.insert(key, cached);
        candidates.map_err(|source| super::errors::projective_error(label, source))?
    };
    let mut points = Vec::new();
    let mut lines = Vec::new();
    for (line, multiplicity) in candidates {
        let [a, b, c] = line.coefficients();
        let candidate = ProjectivePoint::new(a, b, c)
            .map_err(|source| super::errors::projective_error(label, source))?;
        for _ in 0..multiplicity {
            points.push(candidate);
            lines.push(line);
        }
    }
    Ok(context
        .branches
        .point_tangents
        .entry((point_label.clone(), conic_label.clone()))
        .or_default()
        .assign_projective_lines(&points, &lines, None, 2))
}
