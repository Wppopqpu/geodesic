use crate::CommandError;

use super::super::{Construction, GeoCommand};

impl Construction {
    pub(super) fn apply_without_history(
        &mut self,
        command: GeoCommand,
    ) -> Result<(), CommandError> {
        match command {
            GeoCommand::AddPoint { .. }
            | GeoCommand::AddLine { .. }
            | GeoCommand::AddTransformed { .. }
            | GeoCommand::Remove { .. } => self.apply_simple(command),
            GeoCommand::MovePoint { .. }
            | GeoCommand::MoveLine { .. }
            | GeoCommand::MovePointOnLocus { .. } => self.apply_move(command),
            GeoCommand::AddIntersection { .. }
            | GeoCommand::AddIntersections { .. }
            | GeoCommand::AddRemainingIntersection { .. }
            | GeoCommand::AddRemainingIntersections { .. } => self.apply_intersections(command),
            GeoCommand::AddLineThrough { .. } | GeoCommand::AddAngleBisector { .. } => {
                self.apply_straight_points(command)
            }
            GeoCommand::AddSegment { .. }
            | GeoCommand::AddRay { .. }
            | GeoCommand::AddVector { .. }
            | GeoCommand::AddMidpoint { .. }
            | GeoCommand::AddPerpendicularBisector { .. } => self.apply_real_affine_points(command),
            GeoCommand::AddTriangleCenter { .. }
            | GeoCommand::AddEtcCenter { .. }
            | GeoCommand::AddEtcCenterExtraversion { .. } => self.apply_triangle_centers(command),
            GeoCommand::AddParallelThrough { .. }
            | GeoCommand::AddPerpendicularThrough { .. }
            | GeoCommand::AddPerpendicularFoot { .. }
            | GeoCommand::AddLineAngleBisectors { .. }
            | GeoCommand::AddPointOnLocus { .. } => self.apply_straight_loci(command),
            command => self.apply_curved_or_polygon(command),
        }
    }

    fn apply_curved_or_polygon(&mut self, command: GeoCommand) -> Result<(), CommandError> {
        match command {
            GeoCommand::AddCircleCenterPoint { .. }
            | GeoCommand::AddCircleDiameter { .. }
            | GeoCommand::AddCircleCenterRadius { .. }
            | GeoCommand::AddCircleThreePoints { .. } => self.apply_circle(command),
            GeoCommand::AddConicFivePoints { .. }
            | GeoCommand::AddEllipseFociPoint { .. }
            | GeoCommand::AddHyperbolaFociPoint { .. } => self.apply_conic_points(command),
            GeoCommand::AddParabolaFocusDirectrix { .. }
            | GeoCommand::AddConicCenter { .. }
            | GeoCommand::AddPoleFromLine { .. }
            | GeoCommand::AddPolarFromPoint { .. }
            | GeoCommand::AddPolarConic { .. }
            | GeoCommand::AddTangentAtPoint { .. }
            | GeoCommand::AddTangentPoint { .. }
            | GeoCommand::AddTangentFromPoint { .. }
            | GeoCommand::AddCommonTangent { .. }
            | GeoCommand::AddRemainingTangentFromPoint { .. }
            | GeoCommand::AddRemainingCommonTangent { .. } => self.apply_conic_loci(command),
            GeoCommand::AddCircularArc { .. }
            | GeoCommand::AddCircularSector { .. }
            | GeoCommand::AddSemicircle { .. } => self.apply_curve(command),
            GeoCommand::AddFilledPolygon { .. }
            | GeoCommand::AddPolygonArea { .. }
            | GeoCommand::AddTranslatedPolygon { .. }
            | GeoCommand::RestoreFilledPolygon { .. }
            | GeoCommand::AddRegularPolygon { .. }
            | GeoCommand::RestoreRegularPolygon { .. }
            | GeoCommand::AddRegularPolygonVertex { .. }
            | GeoCommand::TranslateFilledPolygon { .. } => self.apply_polygon(command),
            _ => unreachable!("only curved and polygon commands are routed here"),
        }
    }
}
