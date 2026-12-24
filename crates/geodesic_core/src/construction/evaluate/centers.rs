use crate::{Construction, EvaluationError, GeometricObject, Label, ObjectDefinition};

use super::EvaluationContext;

impl Construction {
    pub(super) fn evaluate_triangle_center(
        &self,
        label: &Label,
        definition: &ObjectDefinition,
        context: &mut EvaluationContext,
    ) -> Result<GeometricObject, EvaluationError> {
        match definition {
            ObjectDefinition::TriangleCenter {
                first,
                second,
                third,
                weights,
            } => Ok(GeometricObject::Point(self.triangle_center_dependency(
                label, first, second, third, *weights, context,
            )?)),
            ObjectDefinition::EtcCenter {
                id,
                first,
                second,
                third,
                mode,
            } => {
                let points = [
                    self.point_dependency(label, first, context)?,
                    self.point_dependency(label, second, context)?,
                    self.point_dependency(label, third, context)?,
                ];
                Ok(GeometricObject::Point(super::super::etc::evaluate(
                    label, *id, points, *mode,
                )?))
            }
            _ => unreachable!("only triangle centers are routed here"),
        }
    }
}
