use super::super::{Construction, GeometricObject, ObjectDefinition};
use super::EvaluationContext;
use crate::{EvaluationError, Label};

impl Construction {
    pub(super) fn evaluate_basic_dependent(
        &self,
        label: &Label,
        definition: &ObjectDefinition,
        context: &mut EvaluationContext,
    ) -> Result<GeometricObject, EvaluationError> {
        match definition {
            ObjectDefinition::LineThrough { .. }
            | ObjectDefinition::ParallelThrough { .. }
            | ObjectDefinition::PerpendicularThrough { .. } => {
                self.evaluate_straight_lines(label, definition, context)
            }
            ObjectDefinition::AngleBisector { .. } | ObjectDefinition::LineAngleBisector { .. } => {
                self.evaluate_angle_bisectors(label, definition, context)
            }
            ObjectDefinition::Segment { .. }
            | ObjectDefinition::Ray { .. }
            | ObjectDefinition::Vector { .. }
            | ObjectDefinition::Midpoint { .. }
            | ObjectDefinition::EtcCenter { .. }
            | ObjectDefinition::TriangleCenter { .. }
            | ObjectDefinition::PerpendicularBisector { .. }
            | ObjectDefinition::PerpendicularFoot { .. }
            | ObjectDefinition::PointOnLocus { .. } => {
                self.evaluate_bounded(label, definition, context)
            }
            ObjectDefinition::CircleCenterPoint { .. }
            | ObjectDefinition::CircleDiameter { .. }
            | ObjectDefinition::CircleCenterRadius { .. }
            | ObjectDefinition::CircleThreePoints { .. } => {
                self.evaluate_circles(label, definition, context)
            }
            _ => unreachable!("evaluate_basic_dependent routes only basic definitions"),
        }
    }

    pub(super) fn evaluate_complex_dependent(
        &self,
        label: &Label,
        definition: &ObjectDefinition,
        context: &mut EvaluationContext,
    ) -> Result<GeometricObject, EvaluationError> {
        match definition {
            ObjectDefinition::FilledPolygon { .. }
            | ObjectDefinition::TranslatedPolygon { .. }
            | ObjectDefinition::PolygonArea { .. }
            | ObjectDefinition::RegularPolygon { .. }
            | ObjectDefinition::RegularPolygonVertex { .. } => {
                self.evaluate_polygon(label, definition, context)
            }
            ObjectDefinition::Intersection { .. }
            | ObjectDefinition::RemainingIntersection { .. }
            | ObjectDefinition::Transformed { .. } => {
                self.evaluate_derived(label, definition, context)
            }
            _ => unreachable!("evaluate_complex_dependent routes only complex definitions"),
        }
    }

    pub(super) fn evaluate_conic_or_tangent(
        &self,
        label: &Label,
        definition: &ObjectDefinition,
        context: &mut EvaluationContext,
    ) -> Result<GeometricObject, EvaluationError> {
        match definition {
            ObjectDefinition::ConicFivePoints { .. }
            | ObjectDefinition::EllipseFociPoint { .. }
            | ObjectDefinition::HyperbolaFociPoint { .. }
            | ObjectDefinition::ParabolaFocusDirectrix { .. }
            | ObjectDefinition::ConicCenter { .. }
            | ObjectDefinition::PoleFromLine { .. }
            | ObjectDefinition::PolarFromPoint { .. }
            | ObjectDefinition::TangentPoint { .. } => {
                self.evaluate_conic_points(label, definition, context)
            }
            ObjectDefinition::PolarConic { .. } => {
                self.evaluate_polar_conic(label, definition, context)
            }
            ObjectDefinition::TangentAtPoint { .. } => {
                self.evaluate_dual_conic_point(label, definition, context)
            }
            ObjectDefinition::TangentFromPoint { .. }
            | ObjectDefinition::CommonTangent { .. }
            | ObjectDefinition::RemainingTangentFromPoint { .. }
            | ObjectDefinition::RemainingCommonTangent { .. } => {
                self.evaluate_tangent(label, definition, context)
            }
            _ => unreachable!("evaluate_conic_or_tangent routes only conic definitions"),
        }
    }
}
