use super::super::{Construction, GeometricObject, ObjectDefinition};
use super::EvaluationContext;
use crate::{EvaluationError, Label};

use super::errors::projective_error;

impl Construction {
    pub(super) fn evaluate_polar_conic(
        &self,
        label: &Label,
        definition: &ObjectDefinition,
        context: &mut EvaluationContext,
    ) -> Result<GeometricObject, EvaluationError> {
        let ObjectDefinition::PolarConic {
            reference,
            target,
            mode,
        } = definition
        else {
            unreachable!("evaluate_polar_conic receives only polar conics");
        };
        let reference = self.conic_dependency(label, reference, context)?;
        let target = self.conic_dependency(label, target, context)?;
        Ok(GeometricObject::Conic(
            reference
                .polar_conic(&target, *mode)
                .map_err(|source| projective_error(label, source))?,
        ))
    }
}
