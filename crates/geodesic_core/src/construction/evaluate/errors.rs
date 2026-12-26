use crate::{EvaluationError, Label, ProjectiveError};

pub(super) fn projective_error(label: &Label, source: ProjectiveError) -> EvaluationError {
    EvaluationError::Projective {
        label: label.clone(),
        source,
    }
}

pub(super) fn is_recoverably_undefined(error: &EvaluationError) -> bool {
    matches!(
        error,
        EvaluationError::Projective { .. }
            | EvaluationError::EtcCenter { .. }
            | EvaluationError::Polygon { .. }
            | EvaluationError::MissingPolygonVertex { .. }
            | EvaluationError::UndefinedDependency { .. },
    )
}
